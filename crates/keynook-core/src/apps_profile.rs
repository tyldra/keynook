use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::KeyName;
use crate::private_files::write_private;

/// The names Keynook last gave apps from a profile's keys, in `apps-profile.json`, so a name
/// that only a profile filled leaves the session when the profile goes off.
#[derive(Debug, Clone)]
pub struct OverrideLog {
    pub file: PathBuf,
}

impl OverrideLog {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("apps-profile.json"),
        }
    }

    pub fn load(&self) -> Vec<KeyName> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice::<Vec<String>>(&data).ok())
            .unwrap_or_default()
            .iter()
            .filter_map(|raw| KeyName::new(raw).ok())
            .collect()
    }

    pub fn save(&self, names: &[KeyName]) -> std::io::Result<()> {
        let mut raw: Vec<&str> = names.iter().map(KeyName::as_str).collect();
        raw.sort_unstable();
        write_private(
            &self.file,
            &serde_json::to_vec(&raw).map_err(std::io::Error::other)?,
        )
    }
}

/// A file Keynook rewrites whenever keys or profiles change, so every open terminal notices
/// at its next command and loads its keys again.
#[derive(Debug, Clone)]
pub struct ChangeStamp {
    pub file: PathBuf,
}

impl ChangeStamp {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("changed"),
        }
    }

    pub fn bump(&self) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // Best effort: a terminal that misses one change reloads at the next.
        let _ = write_private(
            &self.file,
            format!("{nanos}-{}\n", std::process::id()).as_bytes(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_round_trips_sorted_and_the_stamp_changes() {
        let directory = tempfile::tempdir().unwrap();
        let log = OverrideLog::new(directory.path());
        assert!(log.load().is_empty());
        log.save(&[KeyName::new("B").unwrap(), KeyName::new("A").unwrap()])
            .unwrap();
        assert_eq!(std::fs::read_to_string(&log.file).unwrap(), r#"["A","B"]"#);
        assert_eq!(log.load().len(), 2);
        let stamp = ChangeStamp::new(directory.path());
        stamp.bump();
        let first = std::fs::read_to_string(&stamp.file).unwrap();
        stamp.bump();
        assert_ne!(first, std::fs::read_to_string(&stamp.file).unwrap());
    }
}
