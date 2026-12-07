//! `keynook env-file`: a `.env` that is never written to disk.

use crate::Outcome;

/// Serve the project's keys as a .env file that never touches the disk.
///
/// Puts a named pipe at the project's .env (or PATH) and answers each read with the
/// project's names and values while it is approved. Tools that read .env themselves
/// (frameworks, Docker Compose) work unchanged. Runs until you press Ctrl-C, then removes
/// the pipe. macOS and Linux.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct EnvFile {
    /// Where the pipe goes; the project's .env by default.
    path: Option<std::path::PathBuf>,
}

#[cfg(not(unix))]
impl EnvFile {
    pub fn run(&self) -> Outcome {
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
        unix::serve(self.path.as_deref())
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod unix {
    use std::ffi::CString;
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::OnceLock;

    use keynook_core::{Access, KeynookError};
    use time::OffsetDateTime;

    use crate::Outcome;
    use crate::context::Context;
    use crate::terminal;

    static PIPE: OnceLock<CString> = OnceLock::new();

    extern "C" fn remove_and_exit(signal: libc::c_int) {
        if let Some(path) = PIPE.get() {
            // SAFETY: unlink and _exit are async-signal-safe; the path lives for the process.
            unsafe { libc::unlink(path.as_ptr()) };
        }
        // SAFETY: as above.
        unsafe { libc::_exit(128 + signal) };
    }

    pub fn serve(path: Option<&Path>) -> Outcome {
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
        // SAFETY: the handler only calls async-signal-safe functions.
        unsafe {
            for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                libc::signal(signal, remove_and_exit as *const () as libc::sighandler_t);
            }
        }
        exclude_from_git(&project.root, &path);
        terminal::say(&format!(
            "Serving {} for {}. Press Ctrl-C to stop; the pipe goes with it.",
            context.display(&path),
            project.name()
        ));
        loop {
            // Blocks until a program opens the file to read it.
            let mut pipe = match std::fs::OpenOptions::new().write(true).open(&path) {
                Ok(pipe) => pipe,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let _ = std::fs::remove_file(&path);
                    return Err(
                        KeynookError::new(format!("The pipe stopped working: {error}")).into(),
                    );
                }
            };
            let plan = context.keynook.plan(&project)?;
            let text = match context
                .keynook
                .access(&plan, Some(".env"), OffsetDateTime::now_utc())
            {
                Access::Granted(_) => {
                    let mut text = String::new();
                    for (name, value) in context.keynook.values(&plan)? {
                        text.push_str(&format!("{name}={}\n", quoted(value.exposed())));
                    }
                    text
                }
                Access::Denied | Access::Unavailable(_) => {
                    terminal::dim("A read wasn't approved; it got an empty file.");
                    String::new()
                }
            };
            // A reader that closed early is its own business.
            let _ = pipe.write_all(text.as_bytes());
        }
    }

    /// Double quotes, with the characters .env readers treat specially escaped.
    fn quoted(value: &str) -> String {
        format!(
            "\"{}\"",
            value
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('$', "\\$")
        )
    }

    /// Keeps the pipe out of `git status` without touching the project's .gitignore.
    fn exclude_from_git(root: &Path, path: &Path) {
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
}
