//! `keynook env-file`: a `.env` that is never written to disk.

use crate::Outcome;
use crate::context::Context;
use crate::terminal;

/// Serve the project's .env files without writing them to disk.
///
/// on: from now on its .env, and a .env.<profile> for each profile (.env.dev, .env.qa,
/// .env.prod; dev and prod also as .env.development and .env.production), are always
/// there, served by Keynook in the background. Tools that read them (Next.js, Vite,
/// node --env-file, dotenv, Docker Compose) get that profile's values with nothing in front
/// of the command. .env holds the keys the project reads that no profile fills. off: stops
/// it and removes them. macOS and Linux.
///
/// With a PATH or a command instead, it serves one file only while it runs:
///
///   keynook env-file -- docker compose up
///
/// With a command after --, the pipe is there while the command runs and goes when it
/// ends. Without one, it serves until you press Ctrl-C.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct EnvFile {
    /// on or off; or where the pipe goes, the project's .env by default.
    path: Option<std::path::PathBuf>,
    /// Serve this profile of the project (dev, qa, prod...) instead of its default one.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
    /// The command to run while the pipe is there, after --.
    #[arg(last = true, value_name = "COMMAND")]
    command: Vec<String>,
}

impl EnvFile {
    /// `on` or `off`, with no command.
    fn state(&self) -> Option<bool> {
        if !self.command.is_empty() {
            return None;
        }
        match self.path.as_deref().and_then(std::path::Path::to_str) {
            Some("on") => Some(true),
            Some("off") => Some(false),
            _ => None,
        }
    }
}

/// Turns serving the project's profiles as .env files on or off.
fn turn(on: bool) -> Outcome {
    use keynook_core::env_files;
    use keynook_core::platform::command::SystemCommandRunner;

    let context = Context::current();
    let project = context.project_here()?;
    if !cfg!(unix) {
        return Err(keynook_core::KeynookError::with_hint(
            "Windows has no named pipes in the file system, so Keynook can't serve .env files here.",
            "Start the program with: keynook run -- <command>",
        )
        .into());
    }
    let environment = &context.environment;
    let preview = environment.is_preview() && !environment.home_is_stand_in();
    if on {
        context.keynook.set_env_files(&project, true)?;
        let entry = context.keynook.projects().load(&project)?;
        let kept = env_files::real_files(&project.root, &entry);
        let served: Vec<String> = env_files::files(&entry)
            .into_iter()
            .map(|(file, _)| file)
            .filter(|file| !kept.contains(file))
            .collect();
        let launcher = keynook_core::shared::login_launcher(environment, &context.executable);
        if preview {
            terminal::say(
                "A preview copy doesn't start the background server. Run it in another terminal:",
            );
            terminal::say(&format!("  {launcher} __serve"));
        } else {
            env_files::start_service(environment, &launcher, &SystemCommandRunner, false)?;
        }
        terminal::say(&format!(
            "{} now has {}, served by Keynook with nothing on disk. Tools that read them get their values; a new profile adds its own.",
            project.name(),
            served.join(", ")
        ));
        for file in kept {
            terminal::dim(&format!(
                "Left {file} alone: it's a real file. Move its values with keynook scan, then delete it."
            ));
        }
        return Ok(());
    }
    context.keynook.set_env_files(&project, false)?;
    let entry = context.keynook.projects().load(&project)?;
    let mut problems = Vec::new();
    if !env_files::any(environment) && !preview {
        // The server removes its pipes as it stops.
        problems = env_files::stop_service(environment, &SystemCommandRunner);
    }
    // A running server removes them within a moment; any left go here.
    for _ in 0..30 {
        let left = env_files::files(&entry)
            .iter()
            .any(|(file, _)| env_files::is_pipe(&project.root.join(file)));
        if !left {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    env_files::remove_pipes(&project.root, &entry);
    terminal::say(&format!(
        "{} no longer serves its profiles as .env files.",
        project.name()
    ));
    for problem in problems {
        terminal::warn(&problem);
    }
    Ok(())
}

#[cfg(not(unix))]
impl EnvFile {
    pub fn run(&self) -> Outcome {
        if let Some(on) = self.state() {
            return turn(on);
        }
        Err(keynook_core::KeynookError::with_hint(
            "Windows has no named pipes in the file system, so Keynook can't serve a .env file here.",
            "Start the program with: keynook run -- <command>",
        )
        .into())
    }
}

#[cfg(unix)]
impl EnvFile {
    pub fn run(&self) -> Outcome {
        if let Some(on) = self.state() {
            return turn(on);
        }
        let environment = crate::context::env_name(self.profile.as_ref())?;
        if self.command.is_empty() && !terminal::stdin_is_terminal() {
            // A program running commands, such as a coding agent, would wait here for good.
            terminal::warn(
                "Serving until stopped. To run a command with it: keynook env-file -- <command>; to keep the files: keynook env-file on",
            );
        }
        unix::serve(self.path.as_deref(), &self.command, environment)
    }
}

#[cfg(unix)]
pub(crate) use unix::exclude_from_git;

#[cfg(unix)]
#[allow(unsafe_code)]
mod unix {
    use std::ffi::CString;
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::OnceLock;

    use keynook_core::KeynookError;
    use keynook_core::project::{EnvName, Project};

    use crate::context::Context;
    use crate::terminal;
    use crate::{Failure, Outcome};

    static PIPE: OnceLock<CString> = OnceLock::new();

    /// While a command runs, Ctrl-C is the command's to handle: Keynook waits for it to end
    /// and then removes the pipe. A caught signal, unlike an ignored one, goes back to its
    /// default in the command when it starts.
    extern "C" fn wait_for_command(_: libc::c_int) {}

    extern "C" fn remove_and_exit(signal: libc::c_int) {
        if let Some(path) = PIPE.get() {
            // SAFETY: unlink and _exit are async-signal-safe; the path lives for the process.
            unsafe { libc::unlink(path.as_ptr()) };
        }
        // SAFETY: as above.
        unsafe { libc::_exit(128 + signal) };
    }

    pub fn serve(path: Option<&Path>, command: &[String], environment: Option<EnvName>) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let path = path.map_or_else(|| project.root.join(".env"), Path::to_owned);
        if let Ok(metadata) = std::fs::symlink_metadata(&path) {
            use std::os::unix::fs::FileTypeExt;
            if !metadata.file_type().is_fifo() {
                return Err(KeynookError::with_hint(
                    format!("{} is a real file.", context.display(&path)),
                    "Move its keys into your secret store first (keynook scan), then delete it.",
                )
                .into());
            }
            let _ = std::fs::remove_file(&path);
        }
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| KeynookError::new("The path has a NUL byte."))?;
        // SAFETY: mkfifo reads the NUL-terminated path for the call.
        if unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) } != 0 {
            return Err(KeynookError::new(format!(
                "Couldn't make the pipe at {}: {}",
                context.display(&path),
                std::io::Error::last_os_error()
            ))
            .into());
        }
        let _ = PIPE.set(c_path);
        // SAFETY: the handlers only call async-signal-safe functions, or none.
        unsafe {
            for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                libc::signal(signal, remove_and_exit as *const () as libc::sighandler_t);
            }
            if !command.is_empty() {
                libc::signal(
                    libc::SIGINT,
                    wait_for_command as *const () as libc::sighandler_t,
                );
            }
        }
        exclude_from_git(&project.root, &path);
        if command.is_empty() {
            terminal::say(&format!(
                "Serving {} for {}. Press Ctrl-C to stop; the pipe goes with it.",
                context.display(&path),
                project.name()
            ));
            return answer_reads(&context, &project, &path, environment.as_ref());
        }
        let outcome = run_with_pipe(context, project, &path, command, environment);
        let _ = std::fs::remove_file(&path);
        outcome
    }

    /// Answers reads beside the command and returns the command's own exit status.
    fn run_with_pipe(
        context: Context,
        project: Project,
        path: &Path,
        command: &[String],
        environment: Option<EnvName>,
    ) -> Outcome {
        let plan = context.keynook.plan_in(&project, environment.as_ref())?;
        // The command's output is masked as keynook run's is, so a value it prints shows as
        // <NAME>. Its environment gets the same keys the file holds.
        let values = context.keynook.values(&plan)?;
        let mask = context.keynook.settings().mask;
        let served = path.to_owned();
        // The answering thread waits for readers until the process ends; nothing joins it.
        std::thread::spawn(move || {
            if let Err(Failure::Error(error)) =
                answer_reads(&context, &project, &served, environment.as_ref())
            {
                terminal::warn(&format!("keynook: {}", error.message));
            }
        });
        let status = crate::run::start(command, &values, mask)?;
        match crate::run::code(status) {
            0 => Ok(()),
            code => Err(Failure::Exit(code)),
        }
    }

    /// Answers each program that opens `path` with the project's keys. Returns only when
    /// the pipe stops working.
    fn answer_reads(
        context: &Context,
        project: &Project,
        path: &Path,
        environment: Option<&EnvName>,
    ) -> Outcome {
        // What the last lookup failed with, so a tool that reads again and again is told once.
        let mut told = None;
        loop {
            // Blocks until a program opens the file to read it.
            let mut pipe = match std::fs::OpenOptions::new().write(true).open(path) {
                Ok(pipe) => pipe,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let _ = std::fs::remove_file(path);
                    return Err(
                        KeynookError::new(format!("The pipe stopped working: {error}")).into(),
                    );
                }
            };
            let values = context
                .keynook
                .plan_in(project, environment)
                .and_then(|plan| context.keynook.values(&plan));
            match values {
                // A reader that closed early is its own business.
                Ok(values) => {
                    let text = keynook_core::env_files::render(&values);
                    let _ = pipe.write_all(text.as_bytes());
                    told = None;
                }
                // This reader gets an empty file. The next may find the store unlocked.
                Err(error) if told.as_ref() == Some(&error.message) => {}
                Err(error) => {
                    terminal::warn(&format!("keynook: {}", error.message));
                    told = Some(error.message);
                }
            }
            drop(pipe);
            // Lets the reader reach the end and close before the pipe opens again, so it gets
            // one copy.
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Keeps the pipe out of `git status` without touching the project's .gitignore.
    pub fn exclude_from_git(root: &Path, path: &Path) {
        let Ok(relative) = path.strip_prefix(root) else {
            return;
        };
        let exclude = root.join(".git/info/exclude");
        if !root.join(".git").is_dir() {
            return;
        }
        let line = format!("/{}", relative.display());
        let text = std::fs::read_to_string(&exclude).unwrap_or_default();
        if text.lines().any(|l| l.trim() == line) {
            return;
        }
        let _ = std::fs::create_dir_all(root.join(".git/info"));
        let separator = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let _ = std::fs::write(&exclude, format!("{text}{separator}{line}\n"));
    }

    #[cfg(test)]
    mod tests {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        use keynook_core::Keynook;
        use keynook_core::paths::KeynookEnvironment;
        use keynook_core::store::MemoryStore;

        use super::*;

        #[test]
        fn a_read_that_finds_the_store_locked_doesnt_stop_the_next_one() {
            let home = tempfile::tempdir().unwrap();
            let root = home.path().join("app");
            std::fs::create_dir(&root).unwrap();
            std::fs::write(root.join(".env.example"), "A_KEY=\n").unwrap();
            let store = MemoryStore::with(&[("A_KEY", "a-test-value")]);
            let unreadable = Arc::clone(&store.unreadable);
            unreadable.lock().unwrap().insert("A_KEY".into());
            let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
            let context = Context {
                keynook: Keynook {
                    environment: environment.clone(),
                    store: Arc::new(store),
                    store_name: "test store",
                },
                environment,
                executable: "keynook".into(),
            };
            let pipe = root.join(".env");
            let c_path = CString::new(pipe.as_os_str().as_bytes()).unwrap();
            // SAFETY: mkfifo reads the NUL-terminated path for the call.
            assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
            let served = pipe.clone();
            let project = Project::find(&root);
            std::thread::spawn(move || {
                let _ = answer_reads(&context, &project, &served, None);
            });
            // Opened without waiting, so a server that stopped fails the test, not hangs it.
            let read = || {
                let mut file = std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&pipe)
                    .unwrap();
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut text = String::new();
                while text.is_empty() && Instant::now() < deadline {
                    let _ = file.read_to_string(&mut text);
                    std::thread::sleep(Duration::from_millis(5));
                    if !unreadable.lock().unwrap().is_empty() {
                        std::thread::sleep(Duration::from_millis(200));
                        break;
                    }
                }
                text
            };
            assert_eq!(read(), "");
            unreadable.lock().unwrap().clear();
            assert!(read().contains("a-test-value"));
        }
    }
}
