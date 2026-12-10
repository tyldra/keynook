//! The few choices a person makes, in `settings.json` in Keynook's folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Ask the system (Touch ID, Windows Hello, the device password) before a project reads
    /// its keys, and before anything shows a value or widens access. Off, the default, hands
    /// keys to any command started through Keynook without asking.
    pub approval: bool,
    /// How long one approval lasts.
    pub grant_minutes: u32,
    /// Seconds until a copied value is cleared from the clipboard.
    pub clipboard_seconds: u32,
    /// Replace values in the output of `keynook run`.
    pub mask: bool,
    /// Ask before a program reads the .env files `keynook env-file on` serves, even with
    /// approval off; one yes lasts as long as any approval. Off by default: the files read
    /// like any .env file. Prod asks every time either way.
    pub file_approval: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            approval: false,
            grant_minutes: 15,
            clipboard_seconds: 45,
            mask: true,
            file_approval: false,
        }
    }
}

/// An approval length meaning it lasts until the person revokes it: each project asks once.
pub const UNTIL_REVOKED: u32 = 0;

/// The lengths Settings offers for one approval, in minutes.
pub const GRANT_CHOICES: [u32; 6] = [5, 15, 60, 240, 480, UNTIL_REVOKED];
pub const CLIPBOARD_CHOICES: [u32; 4] = [15, 30, 45, 90];

impl Settings {
    /// Keeps hand-edited values sensible.
    fn clamped(mut self) -> Self {
        if self.grant_minutes != UNTIL_REVOKED {
            self.grant_minutes = self.grant_minutes.clamp(1, 24 * 60);
        }
        self.clipboard_seconds = self.clipboard_seconds.clamp(5, 600);
        self
    }
}

#[derive(Debug, Clone)]
pub struct SettingsFile {
    pub file: PathBuf,
}

impl SettingsFile {
    pub fn new(config_directory: &Path) -> Self {
        Self {
            file: config_directory.join("settings.json"),
        }
    }

    /// The saved settings; a missing or unreadable file gives the defaults.
    pub fn load(&self) -> Settings {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice::<Settings>(&data).ok())
            .unwrap_or_default()
            .clamped()
    }

    pub fn save(&self, settings: &Settings) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(settings)
            .map_err(|error| KeynookError::new(format!("Couldn't save the settings: {error}")))?;
        data.push(b'\n');
        write_private(&self.file, &data)
            .map_err(|error| KeynookError::new(format!("Couldn't save the settings: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_odd_values_fall_back() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path());
        assert_eq!(file.load(), Settings::default());
        std::fs::write(&file.file, r#"{"approval": false, "grantMinutes": 5000}"#).unwrap();
        let loaded = file.load();
        assert!(!loaded.approval);
        assert_eq!(loaded.grant_minutes, 24 * 60);
        assert_eq!(loaded.clipboard_seconds, 45);
        file.save(&loaded).unwrap();
        assert_eq!(file.load(), loaded);
    }
}
