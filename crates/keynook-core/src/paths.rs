use std::path::{Path, PathBuf};

/// The service prefix the real Keynook uses; any other makes a preview copy, like keynook-dev.
pub const DEFAULT_SERVICE_PREFIX: &str = "keynook";

/// Where Keynook keeps its files, and the settings tests and other setups can override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeynookEnvironment {
    pub home: PathBuf,
    /// The folder for the registry: `KEYNOOK_CONFIG_DIR`, else `$XDG_CONFIG_HOME/keynook`,
    /// else `~/.config/keynook`; on Windows, else `%APPDATA%\keynook`.
    pub config_directory: PathBuf,
    /// The first part of each stored item's name: `KEYNOOK_SERVICE_PREFIX`, else `keynook`.
    pub service_prefix: String,
    /// See `config_home`.
    config_home: PathBuf,
}

impl KeynookEnvironment {
    /// Reads the settings from `variable`, which looks up an environment variable.
    pub fn new(variable: impl Fn(&str) -> Option<String>, home: PathBuf) -> Self {
        let set = |name: &str| variable(name).filter(|value| !value.is_empty());
        let xdg = set("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|xdg| xdg.is_absolute());
        let config_directory = if let Some(directory) = set("KEYNOOK_CONFIG_DIR") {
            PathBuf::from(directory)
        } else if let Some(xdg) = &xdg {
            xdg.join("keynook")
        } else if let Some(appdata) = set("APPDATA").filter(|_| cfg!(windows)) {
            PathBuf::from(appdata).join("keynook")
        } else {
            home.join(".config").join("keynook")
        };
        let service_prefix =
            set("KEYNOOK_SERVICE_PREFIX").unwrap_or_else(|| DEFAULT_SERVICE_PREFIX.to_owned());
        Self {
            config_home: xdg.unwrap_or_else(|| home.join(".config")),
            home,
            config_directory,
            service_prefix,
        }
    }

    /// The real environment of this process.
    pub fn current() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::new(|name| std::env::var(name).ok(), home)
    }

    /// A copy with stored items of its own, like keynook-dev or a test: it leaves the shell
    /// startup file, the login item and the installed program to the real Keynook.
    pub fn is_preview(&self) -> bool {
        self.service_prefix != DEFAULT_SERVICE_PREFIX
    }

    /// Whether `home` is a stand-in, not the account's own home folder: a preview may
    /// change files there, as a test or a demo does. Never on Windows.
    pub fn home_is_stand_in(&self) -> bool {
        crate::platform::account_home().is_some_and(|account| {
            let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or(path.to_owned());
            canonical(&account) != canonical(&self.home)
        })
    }

    /// `$XDG_CONFIG_HOME`, else `~/.config`: where Linux keeps autostart entries.
    pub fn config_home(&self) -> PathBuf {
        self.config_home.clone()
    }

    /// Shortens a path under the home folder to `~/...` for display.
    pub fn display(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) if !rest.as_os_str().is_empty() => {
                format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display())
            }
            _ => path.display().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn environment(pairs: &[(&str, &str)]) -> KeynookEnvironment {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        KeynookEnvironment::new(|name| map.get(name).cloned(), PathBuf::from("/home/me"))
    }

    #[test]
    fn the_config_folder_follows_the_variables_in_order() {
        assert_eq!(
            environment(&[]).config_directory,
            PathBuf::from("/home/me/.config/keynook")
        );
        // An absolute path on this system: /x, or C:\x on Windows.
        let xdg = if cfg!(windows) { r"C:\x" } else { "/x" };
        assert_eq!(
            environment(&[("XDG_CONFIG_HOME", xdg)]).config_directory,
            PathBuf::from(xdg).join("keynook")
        );
        assert_eq!(
            environment(&[("XDG_CONFIG_HOME", "relative")]).config_directory,
            PathBuf::from("/home/me/.config/keynook")
        );
        assert_eq!(
            environment(&[("KEYNOOK_CONFIG_DIR", "/c"), ("XDG_CONFIG_HOME", xdg)]).config_directory,
            PathBuf::from("/c")
        );
    }

    #[test]
    fn the_folder_for_autostart_entries_follows_the_same_variables() {
        let xdg = if cfg!(windows) { r"C:\x" } else { "/x" };
        assert_eq!(
            environment(&[("XDG_CONFIG_HOME", xdg)]).config_home(),
            PathBuf::from(xdg)
        );
        assert_eq!(
            environment(&[("XDG_CONFIG_HOME", "relative")]).config_home(),
            PathBuf::from("/home/me/.config")
        );
    }

    #[test]
    fn another_prefix_is_a_preview() {
        assert!(!environment(&[]).is_preview());
        assert!(environment(&[("KEYNOOK_SERVICE_PREFIX", "keynook-dev")]).is_preview());
    }

    #[cfg(unix)]
    #[test]
    fn shortens_paths_under_home() {
        let environment = environment(&[]);
        assert_eq!(
            environment.display(Path::new("/home/me/.zshrc")),
            "~/.zshrc"
        );
        assert_eq!(environment.display(Path::new("/etc/zshrc")), "/etc/zshrc");
    }
}
