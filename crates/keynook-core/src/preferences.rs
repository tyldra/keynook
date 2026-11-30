use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;

/// The colour the full-screen view uses for the selection, focus and its one accent.
/// `Terminal` uses the terminal's own cyan, so the view follows its theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Terminal,
    Blue,
    Violet,
    Pink,
}

impl Accent {
    pub const ALL: [Accent; 4] = [Accent::Terminal, Accent::Blue, Accent::Violet, Accent::Pink];

    pub fn raw(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Blue => "blue",
            Self::Violet => "violet",
            Self::Pink => "pink",
        }
    }
}

/// Choices people make in Settings that aren't kept elsewhere, in `preferences.json` next to
/// the registry. The login item and automatic updates have their own homes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    /// Seconds until a copied value is cleared from the clipboard.
    pub clipboard_seconds: u32,
    /// The full-screen view offered to connect terminals and apps, once.
    pub setup_offered: bool,
    pub accent: Accent,
    /// The profile on everywhere, unless a project or a terminal chose its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

/// The clipboard timers Settings offers, in seconds.
pub const CLIPBOARD_CHOICES: [u32; 4] = [15, 30, 45, 90];

impl Default for Preferences {
    fn default() -> Self {
        Self {
            clipboard_seconds: 45,
            setup_offered: false,
            accent: Accent::Terminal,
            profile: None,
        }
    }
}

/// What the file may hold; anything missing or unknown falls back to the default.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    clipboard_seconds: Option<i64>,
    setup_offered: Option<bool>,
    accent: Option<serde_json::Value>,
    profile: Option<String>,
}

impl Preferences {
    fn from_stored(stored: Stored) -> Self {
        Self {
            // A hand-edited file can't turn the timer off or make it absurd.
            clipboard_seconds: stored.clipboard_seconds.unwrap_or(45).clamp(5, 600) as u32,
            setup_offered: stored.setup_offered.unwrap_or(false),
            // An unknown colour, from a newer version or a hand edit, falls back to the terminal's.
            accent: stored
                .accent
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default(),
            profile: stored.profile,
        }
    }
}

/// Reads and writes `Preferences`.
#[derive(Debug, Clone)]
pub struct PreferenceStore {
    pub file: PathBuf,
}

impl PreferenceStore {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("preferences.json"),
        }
    }

    /// The saved preferences; a missing or unreadable file gives the defaults.
    pub fn load(&self) -> Preferences {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice::<Stored>(&data).ok())
            .map(Preferences::from_stored)
            .unwrap_or_default()
    }

    pub fn save(&self, preferences: &Preferences) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(preferences)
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
    fn missing_or_odd_values_fall_back_to_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let store = PreferenceStore::new(directory.path());
        assert_eq!(store.load(), Preferences::default());
        std::fs::write(
            &store.file,
            r#"{"clipboardSeconds": 1, "accent": "rainbow", "profile": "prod"}"#,
        )
        .unwrap();
        let loaded = store.load();
        assert_eq!(loaded.clipboard_seconds, 5);
        assert_eq!(loaded.accent, Accent::Terminal);
        assert_eq!(loaded.profile.as_deref(), Some("prod"));
    }

    #[test]
    fn saves_and_reads_back_the_same_keys_as_the_swift_version() {
        let directory = tempfile::tempdir().unwrap();
        let store = PreferenceStore::new(directory.path());
        let preferences = Preferences {
            clipboard_seconds: 30,
            setup_offered: true,
            accent: Accent::Violet,
            profile: None,
        };
        store.save(&preferences).unwrap();
        let text = std::fs::read_to_string(&store.file).unwrap();
        assert!(
            text.contains("\"clipboardSeconds\": 30") && text.contains("\"accent\": \"violet\"")
        );
        assert_eq!(store.load(), preferences);
    }
}
