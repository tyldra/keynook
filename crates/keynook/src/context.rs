use std::path::{Path, PathBuf};
use std::sync::Arc;

use keynook_core::approval::{Approval, Approver, Request};
use keynook_core::paths::KeynookEnvironment;
use keynook_core::platform;
use keynook_core::project::Project;
use keynook_core::{KeyName, Keynook, KeynookError};

use crate::terminal;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The objects every command works with, built from this process's environment.
pub struct Context {
    pub environment: KeynookEnvironment,
    pub keynook: Keynook,
    /// The path this keynook runs from, for helpers it starts.
    pub executable: String,
}

impl Context {
    pub fn current() -> Self {
        let environment = KeynookEnvironment::current();
        let platform = platform::current(&environment);
        let keynook = Keynook {
            environment: environment.clone(),
            store: platform.store,
            approver: Arc::new(TerminalFallback(platform.approver)),
            store_name: platform.store_name,
        };
        Self {
            executable: executable_path(),
            environment,
            keynook,
        }
    }

    /// The project the current folder belongs to.
    pub fn project_here(&self) -> Result<Project, KeynookError> {
        let folder = std::env::current_dir().map_err(|error| {
            KeynookError::new(format!("Can't read the current folder: {error}"))
        })?;
        Ok(Project::find(&folder))
    }

    pub fn display(&self, path: &Path) -> String {
        self.environment.display(path)
    }

    /// Asks the system whether the person agrees to `what` (no grant is kept). With approval
    /// turned off this is a yes.
    pub fn confirm_person(&self, what: &str) -> Result<(), KeynookError> {
        if !self.keynook.settings().approval {
            return Ok(());
        }
        self.confirm_always(what)
    }

    /// Asks the system whether the person agrees to `what`, even with approval turned off:
    /// for what can't be undone, such as uninstalling.
    pub fn confirm_always(&self, what: &str) -> Result<(), KeynookError> {
        let request = Request {
            project: what.to_owned(),
            command: None,
            keys: 0,
            minutes: 0,
        };
        match self.keynook.approver.approve(&request) {
            Approval::Approved => Ok(()),
            Approval::Denied => Err(KeynookError::new("Not approved; nothing changed.")),
            Approval::Unavailable(reason) => Err(KeynookError::with_hint(
                format!("Couldn't ask for approval: {reason}."),
                "Run it in a terminal on this computer.",
            )),
        }
    }
}

/// The system's prompt, and when that can't show (over SSH, say) a question on the terminal,
/// asked only when a person is clearly there: standard input and error are both terminals.
pub struct TerminalFallback(pub Arc<dyn Approver>);

impl Approver for TerminalFallback {
    fn approve(&self, request: &Request) -> Approval {
        match self.0.approve(request) {
            Approval::Unavailable(reason)
                if terminal::stdin_is_terminal()
                    && terminal::is_terminal(terminal::Stream::Err) =>
            {
                terminal::dim(&format!("({reason}; asking here instead)"));
                if terminal::confirm(&format!("Allow Keynook to {}?", request.reason())) {
                    Approval::Approved
                } else {
                    Approval::Denied
                }
            }
            other => other,
        }
    }
}

/// The path as it was called, without resolving symlinks.
fn executable_path() -> String {
    let invoked = std::env::args().next().unwrap_or_else(|| "keynook".into());
    let invoked_path = Path::new(&invoked);
    if invoked_path.components().count() > 1 {
        let absolute =
            std::path::absolute(invoked_path).unwrap_or_else(|_| invoked_path.to_owned());
        return normalize(&absolute).display().to_string();
    }
    // Only absolute folders: a relative entry such as "." would run whatever keynook is in
    // the folder a helper happens to start in.
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path).filter(|d| d.is_absolute()) {
            for name in [invoked.clone(), format!("{invoked}.exe")] {
                let candidate = directory.join(&name);
                if candidate.is_file() {
                    return candidate.display().to_string();
                }
            }
        }
    }
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or(invoked)
}

/// Drops `.` and resolves `..` without following symlinks.
fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

/// A command-line name as a `KeyName`, reporting a bad one in plain words.
pub fn key_name(raw: &str) -> Result<KeyName, KeynookError> {
    KeyName::new(raw).map_err(|error| KeynookError::new(error.to_string()))
}

/// A profile's name from the command line, as --profile gives it.
pub fn env_name(
    raw: Option<&String>,
) -> Result<Option<keynook_core::project::EnvName>, KeynookError> {
    raw.map(|raw| keynook_core::project::EnvName::new(raw))
        .transpose()
}
