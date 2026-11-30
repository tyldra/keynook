use std::path::{Path, PathBuf};

use keynook_core::apps_profile::{ChangeStamp, OverrideLog};
use keynook_core::paths::KeynookEnvironment;
use keynook_core::platform::{self, Platform};
use keynook_core::preferences::PreferenceStore;
use keynook_core::project::{Profile, ProjectTrust};
use keynook_core::registry::Registry;
use keynook_core::{KeyName, KeynookError, Vault};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The objects every command works with, built from this process's environment.
pub struct Context {
    pub environment: KeynookEnvironment,
    pub vault: Vault,
    pub platform: Platform,
    /// The path this keynook runs from, for the login item and shell integration to call back.
    pub executable: String,
}

impl Context {
    pub fn current() -> Self {
        let environment = KeynookEnvironment::current();
        let platform = platform::current(&environment);
        let preferences = PreferenceStore::new(&environment.config_directory);
        let vault = Vault::new(
            Registry::new(environment.registry_file()),
            platform.store.clone(),
            platform.session.clone(),
        )
        .with_profile(move || {
            preferences
                .load()
                .profile
                .as_deref()
                .and_then(|p| Profile::new(p).ok())
        })
        .with_override_log(OverrideLog::new(&environment.config_directory));
        Self {
            executable: executable_path(),
            environment,
            vault,
            platform,
        }
    }

    /// The project files the person allowed.
    pub fn trust(&self) -> ProjectTrust {
        ProjectTrust::new(&self.environment.config_directory)
    }

    pub fn preferences(&self) -> PreferenceStore {
        PreferenceStore::new(&self.environment.config_directory)
    }

    /// The profile on everywhere, from `keynook profile NAME --global` or Settings.
    pub fn global_profile(&self) -> Option<Profile> {
        self.preferences()
            .load()
            .profile
            .as_deref()
            .and_then(|p| Profile::new(p).ok())
    }

    /// Tells every open terminal to load its keys again at its next command.
    pub fn keys_changed(&self) {
        ChangeStamp::new(&self.environment.config_directory).bump();
    }

    /// Deletes the access log versions up to 0.3.4 kept, so nothing of it stays behind.
    pub fn remove_old_access_log(&self) {
        for name in ["access.log", "access.log.1"] {
            let _ = std::fs::remove_file(self.environment.config_directory.join(name));
        }
    }

    pub fn display(&self, path: &Path) -> String {
        self.environment.display(path)
    }

    pub fn is_build_output(&self) -> bool {
        [
            "/target/debug/",
            "/target/release/",
            "\\target\\debug\\",
            "\\target\\release\\",
            "/.build/",
        ]
        .iter()
        .any(|folder| self.executable.contains(folder))
    }
}

/// The path as it was called, without resolving symlinks, so a link that a package manager
/// keeps up to date stays the path the login item runs.
fn executable_path() -> String {
    let invoked = std::env::args().next().unwrap_or_else(|| "keynook".into());
    let invoked_path = Path::new(&invoked);
    if invoked_path.components().count() > 1 {
        let absolute =
            std::path::absolute(invoked_path).unwrap_or_else(|_| invoked_path.to_owned());
        return normalize(&absolute).display().to_string();
    }
    // Only absolute folders: a relative entry such as "." would make shells and the login
    // item run whatever keynook is in the folder they happen to be in.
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

/// NAME, or NAME_PROFILE with a profile: the key that holds that profile's value.
pub fn profiled_name(raw: &str, profile: Option<&str>) -> Result<KeyName, KeynookError> {
    let name = key_name(raw)?;
    let Some(profile) = profile else {
        return Ok(name);
    };
    let chosen = Profile::new(profile)?;
    chosen.variant(&name).ok_or_else(|| {
        KeynookError::new(format!(
            "{name}{} isn't a name Keynook can store.",
            chosen.suffix()
        ))
    })
}
