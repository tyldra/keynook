//! Grants: a person's approval for one project to read its keys, until a time.
//!
//! Grants limit when Keynook hands keys out. They are not a defence against code already
//! running as the person, which can read this file and the secret store directly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;
use crate::project::ProjectId;
use crate::updates::{parse_rfc3339, rfc3339};

/// `grants.json` in Keynook's folder: project id -> when the grant ends.
#[derive(Debug, Clone)]
pub struct Grants {
    pub file: PathBuf,
}

impl Grants {
    pub fn new(config_directory: &Path) -> Self {
        Self {
            file: config_directory.join("grants.json"),
        }
    }

    fn load(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn save(&self, grants: &BTreeMap<String, String>) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(grants)
            .map_err(|error| KeynookError::new(format!("Couldn't save the grant: {error}")))?;
        data.push(b'\n');
        write_private(&self.file, &data).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", self.file.display()))
        })
    }

    /// When `project`'s grant ends, if it is still active at `now`.
    pub fn active(&self, project: &ProjectId, now: OffsetDateTime) -> Option<OffsetDateTime> {
        self.load()
            .get(project.as_str())
            .and_then(|text| parse_rfc3339(text))
            .filter(|until| *until > now)
    }

    /// Grants `project` until `until`, and drops grants that have ended.
    pub fn grant(
        &self,
        project: &ProjectId,
        until: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<()> {
        let mut grants = self.load();
        grants.retain(|_, text| parse_rfc3339(text).is_some_and(|end| end > now));
        grants.insert(project.as_str().to_owned(), rfc3339(until));
        self.save(&grants)
    }

    /// Ends `project`'s grant, or every grant. Returns how many ended.
    pub fn revoke(&self, project: Option<&ProjectId>, now: OffsetDateTime) -> Result<usize> {
        let mut grants = self.load();
        let before = grants.len();
        match project {
            Some(project) => {
                grants.remove(project.as_str());
            }
            None => grants.clear(),
        }
        grants.retain(|_, text| parse_rfc3339(text).is_some_and(|end| end > now));
        let ended = before - grants.len();
        if grants.is_empty() {
            let _ = std::fs::remove_file(&self.file);
            return Ok(ended);
        }
        self.save(&grants)?;
        Ok(ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use time::Duration;

    #[test]
    fn a_grant_lasts_until_it_ends_or_is_revoked() {
        let folder = tempfile::tempdir().unwrap();
        let grants = Grants::new(folder.path());
        let project = ProjectId::of_folder(Path::new("/p"));
        let other = ProjectId::of_folder(Path::new("/q"));
        let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
        assert_eq!(grants.active(&project, now), None);
        grants
            .grant(&project, now + Duration::minutes(15), now)
            .unwrap();
        assert!(
            grants
                .active(&project, now + Duration::minutes(14))
                .is_some()
        );
        assert_eq!(grants.active(&project, now + Duration::minutes(15)), None);
        assert_eq!(grants.active(&other, now), None);
        assert_eq!(grants.revoke(Some(&project), now).unwrap(), 1);
        assert_eq!(grants.active(&project, now), None);
        assert!(!grants.file.exists());
    }
}
