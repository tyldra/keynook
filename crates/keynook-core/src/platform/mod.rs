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

/// The user's account name, which every stored item is saved under. On macOS and Linux it is
/// the login name the system has for this process's user, as `NSUserName()` gave the Swift
/// version: environment variables differ between shells (zsh sets `USERNAME`, a container
/// may set none), and an item saved under one name is invisible under another. The variables
/// only fill in where the system has no name, and on Windows, whose store doesn't use it.
pub fn account_name() -> String {
    #[cfg(unix)]
    if let Some(name) = login_name() {
        return name;
    }
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "keynook".into())
}

/// This process's user's login name from the user database.
#[cfg(unix)]
#[allow(unsafe_code)]
fn login_name() -> Option<String> {
    let mut buffer = vec![0 as libc::c_char; 4096];
    // SAFETY: passwd is plain data; getpwuid_r fills it in or leaves it unused.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: getpwuid_r writes the entry into `entry` and its strings into `buffer`, both
    // owned here and passed with their real sizes; `found` ends up null or pointing at `entry`.
    let status = unsafe {
        libc::getpwuid_r(
            libc::geteuid(),
            &mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        )
    };
    if status != 0 || found.is_null() || entry.pw_name.is_null() {
        return None;
    }
    // SAFETY: pw_name points into `buffer`, which is still alive, at a NUL-terminated string.
    let name = unsafe { std::ffi::CStr::from_ptr(entry.pw_name) };
    name.to_str()
        .ok()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_account_name_is_the_login_name_whatever_the_shell_sets() {
        let name = login_name().expect("the user database names this user");
        assert!(!name.is_empty());
        assert_eq!(account_name(), name);
    }
}
