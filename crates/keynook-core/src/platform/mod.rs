//! Each system's secret store, session environment and login item. Everything else in
//! Keynook goes through the traits here, so the rules are the same on every system.

pub mod command;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use std::sync::Arc;

use crate::error::Result;
use crate::paths::KeynookEnvironment;
use crate::vault::{SecretStore, SessionEnvironment};

/// What a login item is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStatus {
    NotInstalled,
    /// `program` is what it runs, when Keynook can read it; `loaded` says whether the system
    /// has it active now.
    Installed {
        program: Option<String>,
        loaded: bool,
    },
}

/// Runs `keynook publish --quiet` at each login, so apps opened afterwards get every key and
/// new versions install by themselves.
pub trait LoginItem: Send + Sync {
    /// Writes it and turns it on; on macOS and Linux it also runs once now.
    fn install(&self, executable: &str) -> Result<()>;
    /// Turns it off and deletes it. Returns false when it wasn't installed.
    fn uninstall(&self) -> Result<bool>;
    fn status(&self) -> AgentStatus;
    /// The file or task that holds it, to show people.
    fn location(&self) -> String;
}

/// This system's pieces, ready to use.
pub struct Platform {
    pub store: Arc<dyn SecretStore>,
    /// None where apps get no keys: Windows, or Linux without a systemd user session.
    pub session: Option<Arc<dyn SessionEnvironment>>,
    pub login_item: Box<dyn LoginItem>,
    /// What the secret store is called here: "Keychain", "Secret Service", "Credential Manager".
    pub store_name: &'static str,
    /// Why apps get no keys, when they don't.
    pub no_apps_reason: Option<String>,
}

/// The pieces for the system this runs on.
pub fn current(environment: &KeynookEnvironment) -> Platform {
    #[cfg(target_os = "macos")]
    return macos::platform(environment);
    #[cfg(target_os = "linux")]
    return linux::platform(environment);
    #[cfg(windows)]
    return windows::platform(environment);
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    compile_error!("Keynook runs on macOS, Linux and Windows.");
}

/// The user's account name, which every stored item is saved under.
pub fn account_name() -> String {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "keynook".into())
}
