//! Projects: found from the folder a command runs in, with nothing written into them.
//!
//! A project's identity is its git remote, so a moved folder or a second clone is the same
//! project; without a remote it is the repository's folder, and outside git the folder
//! itself. What Keynook remembers about a project lives in its own folder, one file each.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::KeyName;
use crate::error::{KeynookError, Result};
use crate::private_files::{make_private_directory, write_private};

/// What makes two folders the same project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectId(String);

impl ProjectId {
    pub fn of_remote(remote: &str) -> Option<Self> {
        normalize_remote(remote).map(|r| Self(format!("git:{r}")))
    }

    pub fn of_folder(folder: &Path) -> Self {
        Self(format!("path:{}", folder.display()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file name its entry is saved under.
    fn file_name(&self) -> String {
        let digest = Sha256::digest(self.0.as_bytes());
        let hex: String = digest.iter().take(10).map(|b| format!("{b:02x}")).collect();
        format!("{hex}.json")
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A project found from a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    /// The repository's top folder, or the folder itself outside git.
    pub root: PathBuf,
}

impl Project {
    /// The project `folder` belongs to.
    pub fn find(folder: &Path) -> Self {
        let mut current = Some(folder);
        while let Some(candidate) = current {
            let git = candidate.join(".git");
            if git.exists() {
                let id = git_config(&git)
                    .and_then(|config| origin_url(&config))
                    .and_then(|url| ProjectId::of_remote(&url))
                    .unwrap_or_else(|| ProjectId::of_folder(candidate));
                return Self {
                    id,
                    root: candidate.to_owned(),
                };
            }
            current = candidate.parent();
        }
        Self {
            id: ProjectId::of_folder(folder),
            root: folder.to_owned(),
        }
    }

    /// The name people know it by: the remote's last part, or the folder's name.
    pub fn name(&self) -> String {
        if let Some(remote) = self.id.as_str().strip_prefix("git:") {
            return remote.rsplit('/').next().unwrap_or(remote).to_owned();
        }
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.root.display().to_string())
    }
}

/// The text of a repository's config. `.git` is a folder, or in a worktree or submodule a
/// file that points at one, whose `commondir` holds the shared config.
fn git_config(git: &Path) -> Option<String> {
    let folder = if git.is_dir() {
        git.to_owned()
    } else {
        let text = std::fs::read_to_string(git).ok()?;
        let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
        let target = git.parent()?.join(target);
        match std::fs::read_to_string(target.join("commondir")) {
            Ok(common) => target.join(common.trim()),
            Err(_) => target,
        }
    };
    std::fs::read_to_string(folder.join("config")).ok()
}

/// The `url` under `[remote "origin"]`.
fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line.replace(' ', "") == "[remote\"origin\"]";
            continue;
        }
        if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "url"
        {
            return Some(value.trim().to_owned());
        }
    }
    None
}

/// `git@github.com:Owner/Repo.git`, `https://user@github.com/Owner/Repo` and
/// `ssh://git@github.com/Owner/Repo.git` all become `github.com/owner/repo`.
pub fn normalize_remote(remote: &str) -> Option<String> {
    let mut rest = remote.trim();
    if let Some((_, after)) = rest.split_once("://") {
        rest = after;
    } else if let Some((host, path)) = rest.split_once(':')
        && !host.contains('/')
    {
        // scp-like: user@host:path
        let host = host.rsplit('@').next().unwrap_or(host);
        return join_remote(host, path);
    } else {
        return None;
    }
    let rest = rest.rsplit_once('@').map_or(rest, |(_, after)| after);
    let (host, path) = rest.split_once('/')?;
    let host = host.split(':').next().unwrap_or(host);
    join_remote(host, path)
}

fn join_remote(host: &str, path: &str) -> Option<String> {
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{host}/{path}").to_lowercase())
}

/// What Keynook remembers about a project: the names a person added or removed on top of
/// what its files list, and which key fills a name when they differ.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEntry {
    pub id: Option<ProjectId>,
    /// Where it was last used, to show people.
    #[serde(default)]
    pub root: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub added: BTreeSet<KeyName>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<KeyName>,
    /// Name the program reads -> key that fills it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<KeyName, KeyName>,
    /// Its profiles, such as dev, qa and prod. Each holds its own values under the
    /// names the program reads; the values live in the secret store.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub environments: BTreeSet<EnvName>,
    /// The profile chosen with `keynook profile NAME`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<EnvName>,
    /// Whether shells inside it load its keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shell: bool,
    /// Whether its profiles are served as .env files (`keynook env-file on`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub files: bool,
}

impl ProjectEntry {
    /// The key that fills `name`.
    pub fn key_for(&self, name: &KeyName) -> KeyName {
        self.bindings
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.clone())
    }

    /// The profile its keys come from: the one chosen, else dev when there is one.
    pub fn current_environment(&self) -> Option<EnvName> {
        if let Some(current) = self
            .current
            .as_ref()
            .filter(|c| self.environments.contains(*c))
        {
            return Some(current.clone());
        }
        self.environments
            .iter()
            .find(|e| e.as_str() == "dev")
            .cloned()
    }

    fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.bindings.is_empty()
            && self.environments.is_empty()
            && self.current.is_none()
            && !self.shell
            && !self.files
    }
}

/// The name of a project's profile: lowercase letters, digits, - and _, at most 32.
/// development and production are dev and prod, as .env.development and .env.production
/// mean the same.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnvName(String);

impl EnvName {
    pub fn new(raw: &str) -> Result<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        let name = match lower.as_str() {
            "development" => "dev".to_owned(),
            "production" => "prod".to_owned(),
            _ => lower,
        };
        let valid = !name.is_empty()
            && name.len() <= 32
            && name.starts_with(|c: char| c.is_ascii_alphanumeric())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
        if !valid {
            return Err(KeynookError::new(format!(
                "{raw} isn't a profile name. Use letters, digits, - and _, such as dev, qa or prod."
            )));
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Production: its keys go out only after you approve, every time, even with approval off.
    pub fn is_protected(&self) -> bool {
        matches!(self.0.as_str(), "prod" | "live")
    }
}

impl std::fmt::Display for EnvName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for EnvName {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for EnvName {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        EnvName::new(&raw).map_err(|error| serde::de::Error::custom(error.message))
    }
}

impl Serialize for KeyName {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for KeyName {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        KeyName::new(&raw).map_err(serde::de::Error::custom)
    }
}

/// One file per project under `projects/` in Keynook's folder.
#[derive(Debug, Clone)]
pub struct ProjectBook {
    pub directory: PathBuf,
}

impl ProjectBook {
    pub fn new(config_directory: &Path) -> Self {
        Self {
            directory: config_directory.join("projects"),
        }
    }

    fn file(&self, id: &ProjectId) -> PathBuf {
        self.directory.join(id.file_name())
    }

    /// The entry for `project`; an empty one when there is none yet.
    pub fn load(&self, project: &Project) -> Result<ProjectEntry> {
        let file = self.file(&project.id);
        let mut entry = match std::fs::read(&file) {
            Ok(data) => serde_json::from_slice::<ProjectEntry>(&data).map_err(|error| {
                KeynookError::with_hint(
                    format!("Couldn't read {}: {error}", file.display()),
                    "Fix or delete that file; it holds only names, never values.",
                )
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => ProjectEntry::default(),
            Err(error) => {
                return Err(KeynookError::new(format!(
                    "Couldn't read {}: {error}",
                    file.display()
                )));
            }
        };
        entry.id = Some(project.id.clone());
        entry.root = Some(project.root.clone());
        Ok(entry)
    }

    /// Saves `entry`, or deletes its file when it holds nothing.
    pub fn save(&self, project: &Project, entry: &ProjectEntry) -> Result<()> {
        let file = self.file(&project.id);
        if entry.is_empty() {
            return match std::fs::remove_file(&file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(
                    KeynookError::new(format!("Couldn't delete {}: {error}", file.display())),
                ),
                _ => Ok(()),
            };
        }
        let mut entry = entry.clone();
        entry.id = Some(project.id.clone());
        entry.root = Some(project.root.clone());
        let mut data = serde_json::to_vec_pretty(&entry)
            .map_err(|error| KeynookError::new(format!("Couldn't save the project: {error}")))?;
        data.push(b'\n');
        make_private_directory(&self.directory).map_err(|error| {
            KeynookError::new(format!(
                "Couldn't create {}: {error}",
                self.directory.display()
            ))
        })?;
        write_private(&file, &data).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", file.display()))
        })
    }

    /// Puts back an entry from a backup: as it was when this computer has none for that
    /// project, else with the backup's profiles added. Says whether anything changed.
    pub fn restore(&self, entry: &ProjectEntry) -> Result<bool> {
        let Some(id) = &entry.id else {
            return Ok(false);
        };
        let file = self.file(id);
        let mut merged = match std::fs::read(&file) {
            Ok(data) => match serde_json::from_slice::<ProjectEntry>(&data) {
                Ok(current) => current,
                Err(_) => return Ok(false),
            },
            Err(_) => ProjectEntry::default(),
        };
        let before = merged.clone();
        if merged == ProjectEntry::default() {
            merged = entry.clone();
        } else {
            merged
                .environments
                .extend(entry.environments.iter().cloned());
            if merged.current.is_none() {
                merged.current = entry.current.clone();
            }
        }
        if merged == before {
            return Ok(false);
        }
        make_private_directory(&self.directory).map_err(|error| {
            KeynookError::new(format!(
                "Couldn't create {}: {error}",
                self.directory.display()
            ))
        })?;
        self.rewrite(&file, &merged)?;
        Ok(true)
    }

    /// Every saved entry, for renames and the overview.
    pub fn all(&self) -> Vec<(PathBuf, ProjectEntry)> {
        let Ok(folder) = std::fs::read_dir(&self.directory) else {
            return Vec::new();
        };
        let mut entries: Vec<(PathBuf, ProjectEntry)> = folder
            .filter_map(|item| item.ok())
            .map(|item| item.path())
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .filter_map(|path| {
                let data = std::fs::read(&path).ok()?;
                let entry = serde_json::from_slice(&data).ok()?;
                Some((path, entry))
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    /// Writes an entry read by `all` back to its file.
    pub fn rewrite(&self, file: &Path, entry: &ProjectEntry) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(entry)
            .map_err(|error| KeynookError::new(format!("Couldn't save the project: {error}")))?;
        data.push(b'\n');
        write_private(file, &data).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", file.display()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_in_every_form_name_the_same_project() {
        for remote in [
            "git@github.com:Tyldra/Keynook.git",
            "https://github.com/tyldra/keynook",
            "https://user@github.com/tyldra/keynook.git/",
            "ssh://git@github.com:22/tyldra/keynook.git",
        ] {
            assert_eq!(
                normalize_remote(remote).as_deref(),
                Some("github.com/tyldra/keynook"),
                "{remote}"
            );
        }
        assert_eq!(normalize_remote("/srv/repos/thing"), None);
    }

    #[test]
    fn a_clone_is_named_by_its_remote_and_found_from_a_subfolder() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("app");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        std::fs::write(
            root.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:me/app.git\n",
        )
        .unwrap();
        let project = Project::find(&root.join("src/deep"));
        assert_eq!(project.id.as_str(), "git:github.com/me/app");
        assert_eq!(project.root, root);
        assert_eq!(project.name(), "app");
    }

    #[test]
    fn a_worktree_shares_its_repository_config() {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main");
        let shared = main.join(".git");
        let worktree_git = shared.join("worktrees/wt");
        std::fs::create_dir_all(&worktree_git).unwrap();
        std::fs::write(
            shared.join("config"),
            "[remote \"origin\"]\n\turl = https://example.com/a/b\n",
        )
        .unwrap();
        std::fs::write(worktree_git.join("commondir"), "../..\n").unwrap();
        let wt = folder.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", worktree_git.display()),
        )
        .unwrap();
        assert_eq!(Project::find(&wt).id.as_str(), "git:example.com/a/b");
    }

    #[test]
    fn outside_git_the_folder_is_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let project = Project::find(folder.path());
        assert_eq!(project.id, ProjectId::of_folder(folder.path()));
    }

    #[test]
    fn an_empty_entry_leaves_no_file() {
        let folder = tempfile::tempdir().unwrap();
        let book = ProjectBook::new(folder.path());
        let project = Project::find(folder.path());
        let mut entry = book.load(&project).unwrap();
        entry.added.insert(KeyName::new("A_KEY").unwrap());
        book.save(&project, &entry).unwrap();
        assert_eq!(book.all().len(), 1);
        assert!(
            book.load(&project)
                .unwrap()
                .added
                .contains(&KeyName::new("A_KEY").unwrap())
        );
        entry.added.clear();
        book.save(&project, &entry).unwrap();
        assert!(book.all().is_empty());
    }
}
