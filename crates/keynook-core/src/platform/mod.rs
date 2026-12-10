//! Each system's secret store and approval prompt. Everything else goes through the traits
//! in `store` and `approval`, so the rules are the same on every system.

pub mod command;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use std::sync::Arc;

use crate::approval::Approver;
use crate::paths::KeynookEnvironment;
use crate::store::SecretStore;

/// This system's pieces, ready to use.
pub struct Platform {
    pub store: Arc<dyn SecretStore>,
    pub approver: Arc<dyn Approver>,
    /// What the secret store is called here: "Keychain", "Secret Service", "Credential Manager".
    pub store_name: &'static str,
}

/// The pieces for the system this runs on, its store's listing kept for a moment.
pub fn current(environment: &KeynookEnvironment) -> Platform {
    let platform = system(environment);
    Platform {
        store: Arc::new(crate::store::CachedListing::new(platform.store)),
        ..platform
    }
}

fn system(environment: &KeynookEnvironment) -> Platform {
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
fn login_name() -> Option<String> {
    user_entry()?.0.filter(|name| !name.is_empty())
}

/// The home folder the user database has for this process's user, whatever `HOME` says.
#[cfg(unix)]
pub fn account_home() -> Option<std::path::PathBuf> {
    user_entry()?.1.map(std::path::PathBuf::from)
}

#[cfg(not(unix))]
pub fn account_home() -> Option<std::path::PathBuf> {
    None
}

/// This process's user's login name and home folder from the user database.
#[cfg(unix)]
#[allow(unsafe_code)]
fn user_entry() -> Option<(Option<String>, Option<String>)> {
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
    if status != 0 || found.is_null() {
        return None;
    }
    let text = |field: *const libc::c_char| {
        if field.is_null() {
            return None;
        }
        // SAFETY: a non-null field points into `buffer`, which is still alive, at a
        // NUL-terminated string.
        let text = unsafe { std::ffi::CStr::from_ptr(field) };
        text.to_str().ok().map(str::to_owned)
    };
    Some((text(entry.pw_name), text(entry.pw_dir)))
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
