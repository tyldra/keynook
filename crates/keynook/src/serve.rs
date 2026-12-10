//! `keynook __serve`: the background server behind `keynook env-file on`. It keeps a named
//! pipe at each file of every project in the list (see `keynook_core::env_files`) and answers
//! each read with that file's values, after approval as `keynook run` asks it.
//!
//! Each pipe has a thread that sleeps in `open` until a program reads it, so an idle server
//! costs nothing. The main thread rereads the list when it changes and puts back a pipe
//! someone removed.

use crate::Outcome;

/// Serve the .env files of every project with keynook env-file on. Its service runs it.
#[derive(clap::Args, Debug)]
pub struct Serve;

#[cfg(not(unix))]
impl Serve {
    pub fn run(&self) -> Outcome {
        Err(keynook_core::KeynookError::new(
            "This system has no named pipes in the file system for Keynook to serve .env files.",
        )
        .into())
    }
}

#[cfg(unix)]
impl Serve {
    pub fn run(&self) -> Outcome {
        unix::serve()
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod unix {
    use std::collections::{BTreeMap, BTreeSet};
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use keynook_core::Access;
    use keynook_core::env_files;
    use keynook_core::project::{EnvName, Project};
    use time::OffsetDateTime;

    use crate::Outcome;
    use crate::context::Context;
    use crate::terminal;

    /// How long one answer is reused. A tool that starts reads its files several times within
    /// a moment; that costs one lookup and at most one approval.
    const BURST: Duration = Duration::from_secs(2);
    /// How often the server looks for a changed list or a removed pipe.
    const TICK: Duration = Duration::from_millis(500);

    static STOP: AtomicBool = AtomicBool::new(false);

    extern "C" fn stop(_: libc::c_int) {
        STOP.store(true, Ordering::SeqCst);
    }

    /// Where a pipe's values come from.
    struct Source {
        project: Project,
        profile: Option<EnvName>,
    }

    pub fn serve() -> Outcome {
        // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
        unsafe {
            for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
                libc::signal(signal, stop as *const () as libc::sighandler_t);
            }
        }
        let context = Context::current();
        let list = env_files::list_file(&context.environment);
        let mut pipes: BTreeMap<PathBuf, Arc<AtomicBool>> = BTreeMap::new();
        let mut seen: Option<String> = None;
        let mut reported: BTreeSet<PathBuf> = BTreeSet::new();
        while !STOP.load(Ordering::SeqCst) {
            let text = std::fs::read_to_string(&list).unwrap_or_default();
            // A pipe someone removed comes back. Its thread still waits on the old one, which
            // nothing can open any more; it sleeps there until the server stops.
            let removed = pipes.keys().any(|path| !env_files::is_pipe(path));
            if removed || seen.as_deref() != Some(text.as_str()) {
                pipes.retain(|path, _| env_files::is_pipe(path));
                let wanted = wanted(&context, &text);
                pipes.retain(|path, stopped| {
                    let keep = wanted.contains_key(path);
                    if !keep {
                        close(path, stopped);
                    }
                    keep
                });
                for (path, source) in wanted {
                    if pipes.contains_key(&path) {
                        continue;
                    }
                    match open(&path, source) {
                        Ok(stopped) => {
                            pipes.insert(path, stopped);
                        }
                        Err(why) if reported.insert(path.clone()) => {
                            terminal::warn(&format!("keynook: {}: {why}", path.display()));
                        }
                        Err(_) => {}
                    }
                }
                seen = Some(text);
            }
            std::thread::sleep(TICK);
        }
        for (path, stopped) in &pipes {
            close(path, stopped);
        }
        Ok(())
    }

    /// Every file the listed projects serve, with where its values come from.
    fn wanted(context: &Context, list: &str) -> BTreeMap<PathBuf, Source> {
        let book = context.keynook.projects();
        let mut wanted = BTreeMap::new();
        for root in env_files::listed_roots(list) {
            if !root.is_dir() {
                continue;
            }
            let project = Project::find(&root);
            let Ok(entry) = book.load(&project) else {
                continue;
            };
            if !entry.files {
                continue;
            }
            for (file, profile) in env_files::files(&entry) {
                wanted.insert(
                    project.root.join(file),
                    Source {
                        project: project.clone(),
                        profile,
                    },
                );
            }
        }
        wanted
    }

    /// Makes the pipe and starts answering it. A pipe already there is kept, so a program
    /// that opened it while the server was down gets its answer now. A real file there is
    /// left alone.
    fn open(path: &Path, source: Source) -> Result<Arc<AtomicBool>, String> {
        if !env_files::is_pipe(path) {
            if std::fs::symlink_metadata(path).is_ok() {
                return Err("a real file; Keynook leaves it alone. Move its values with keynook scan, then delete it.".into());
            }
            let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
                .map_err(|_| "the path has a NUL byte".to_owned())?;
            // SAFETY: mkfifo reads the NUL-terminated path for the call.
            if unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) } != 0 {
                return Err(format!(
                    "couldn't make the pipe: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        crate::envfile::exclude_from_git(&source.project.root, path);
        let stopped = Arc::new(AtomicBool::new(false));
        let path = path.to_owned();
        let flag = Arc::clone(&stopped);
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || answer(&path, &source, &flag))
            .map_err(|error| format!("couldn't start serving it: {error}"))?;
        Ok(stopped)
    }

    /// Stops a pipe's thread and removes the pipe.
    fn close(path: &Path, stopped: &AtomicBool) {
        stopped.store(true, Ordering::SeqCst);
        if !env_files::is_pipe(path) {
            return;
        }
        // Opening it to read wakes the thread waiting for a reader; it sees the stop and goes
        // without answering.
        let woken = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path);
        std::thread::sleep(Duration::from_millis(10));
        drop(woken);
        let _ = std::fs::remove_file(path);
    }

    /// Answers each program that reads the pipe, until stopped.
    fn answer(path: &Path, source: &Source, stopped: &AtomicBool) {
        let context = Context::current();
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        while !stopped.load(Ordering::SeqCst) {
            // Blocks until a program opens the file to read it.
            let pipe = match std::fs::OpenOptions::new().write(true).open(path) {
                Ok(pipe) => pipe,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            if stopped.load(Ordering::SeqCst) {
                return;
            }
            let text = values(&context, source, &label);
            let served = Instant::now();
            write(pipe, &text);
            // Within the burst a reader gets the same answer without another lookup. The pause
            // lets the one just served reach the end and close, so it gets one copy.
            while served.elapsed() < BURST && !stopped.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
                match std::fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(path)
                {
                    Ok(pipe) => {
                        blocking(&pipe);
                        write(pipe, &text);
                    }
                    // No reader (ENXIO): look again shortly.
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
    }

    /// What a file holds when reading it wasn't approved: a comment, which every .env reader
    /// skips, saying why it's empty.
    const NOT_APPROVED: &str = "# Keynook left this file empty: reading it wasn't approved.\n";
    const NO_PROMPT: &str = "# Keynook couldn't ask for approval here. Approve this project with: keynook allow --for 1h\n";

    /// After a no, reads within this long get the same no without asking again, so a tool that
    /// rereads, or restarts, doesn't bring the question back at once.
    const REFUSED_FOR: Duration = Duration::from_secs(10);

    /// One question at a time: a tool reading .env and .env.development together gets one
    /// prompt, and the second read finds the grant the first one made. Also holds when each
    /// project was last refused.
    static ASKING: Mutex<Vec<(PathBuf, Instant)>> = Mutex::new(Vec::new());

    /// The file's text, after approval; a comment saying why when it isn't approved.
    fn values(context: &Context, source: &Source, label: &str) -> String {
        let Ok(plan) = context
            .keynook
            .env_file_plan(&source.project, source.profile.as_ref())
        else {
            return String::new();
        };
        {
            let mut refused = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
            refused.retain(|(_, at)| at.elapsed() < REFUSED_FOR);
            if refused.iter().any(|(root, _)| *root == source.project.root) {
                return NOT_APPROVED.into();
            }
            match context
                .keynook
                .access_file(&plan, label, OffsetDateTime::now_utc())
            {
                Access::Granted(_) => {}
                Access::Denied => {
                    refused.push((source.project.root.clone(), Instant::now()));
                    return NOT_APPROVED.into();
                }
                Access::Unavailable(_) => return NO_PROMPT.into(),
            }
        }
        context
            .keynook
            .values(&plan)
            .map(|values| env_files::render(&values))
            .unwrap_or_default()
    }

    fn write(mut pipe: std::fs::File, text: &str) {
        // A reader that closed early is its own business.
        let _ = pipe.write_all(text.as_bytes());
    }

    /// Clears O_NONBLOCK, so a long answer waits for the reader rather than being cut.
    fn blocking(pipe: &std::fs::File) {
        let fd = pipe.as_raw_fd();
        // SAFETY: fcntl reads and sets the flags of a descriptor this File owns.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
            }
        }
    }
}
