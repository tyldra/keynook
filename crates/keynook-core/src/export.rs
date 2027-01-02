//! Exports: keys written out as .env files, for a person who asks for them, such as to hand
//! a profile to a server or a teammate. Each file is readable only by its owner, never
//! replaces a pipe Keynook serves, and is kept out of git when it lands inside a repository.

use std::path::{Path, PathBuf};

use crate::error::{KeynookError, Result};
use crate::private_files::write_private_to;
use crate::project::{EnvName, Project};
use crate::{KeyName, Keynook, SecretValue};

/// One file to write: where, and the names and values it holds.
pub struct Export {
    pub file: PathBuf,
    pub values: Vec<(KeyName, SecretValue)>,
}

impl Export {
    pub fn names(&self) -> Vec<KeyName> {
        self.values.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// What a person asked to export, before files are named.
pub struct Selection {
    /// Your own keys: every one, or these names.
    pub keys: Option<Keys>,
    /// Profiles, each with its project.
    pub profiles: Vec<(Project, EnvName)>,
}

pub enum Keys {
    All,
    Named(Vec<KeyName>),
}

/// The file name for your own keys.
pub const KEYS_FILE: &str = "keys.env";

/// The file name a profile gets: what `keynook env-file on` serves it as.
pub fn profile_file(profile: &EnvName) -> String {
    format!(".env.{profile}")
}

impl Keynook {
    /// The files `selection` makes inside `folder`, values read. Profiles of one project sit
    /// in `folder` itself; of several, each in a folder named after its project.
    pub fn exports(&self, selection: &Selection, folder: &Path) -> Result<Vec<Export>> {
        let mut exports = Vec::new();
        if let Some(keys) = &selection.keys {
            let names = match keys {
                Keys::All => self.keys()?,
                Keys::Named(names) => names.clone(),
            };
            let read = self.values_of(&names)?;
            let missing: Vec<String> = read
                .iter()
                .filter(|(_, value)| value.is_none())
                .map(|(name, _)| name.to_string())
                .collect();
            if !missing.is_empty() {
                return Err(KeynookError::with_hint(
                    format!(
                        "There's no {} in the {}.",
                        missing.join(", "),
                        self.store_name
                    ),
                    "See your keys with: keynook list",
                ));
            }
            exports.push(Export {
                file: folder.join(KEYS_FILE),
                values: read
                    .into_iter()
                    .filter_map(|(name, value)| Some((name, value?)))
                    .collect(),
            });
        }
        let mut projects: Vec<&Project> = Vec::new();
        for (project, _) in &selection.profiles {
            if !projects.iter().any(|p| p.id == project.id) {
                projects.push(project);
            }
        }
        for (project, profile) in &selection.profiles {
            let place = if projects.len() > 1 {
                folder.join(folder_name(project, &projects))
            } else {
                folder.to_owned()
            };
            let plan = self.env_file_plan(project, Some(profile))?;
            exports.push(Export {
                file: place.join(profile_file(profile)),
                values: self.values(&plan)?,
            });
        }
        Ok(exports)
    }
}

/// A project's folder in an export of several: its name, with its parent folder's name too
/// when two of them share a name.
fn folder_name(project: &Project, all: &[&Project]) -> String {
    let name = project.name();
    let shared = all
        .iter()
        .filter(|other| other.id != project.id && other.name() == name)
        .count()
        > 0;
    if !shared {
        return name;
    }
    let parent = project
        .root
        .parent()
        .and_then(Path::file_name)
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{name} ({parent})")
}

/// Writes `export`, readable only by its owner. Without `replace`, an existing file is an
/// error; a pipe Keynook serves is never replaced. Inside a repository, git is told to leave
/// it out first.
pub fn write(export: &Export, replace: bool) -> Result<()> {
    let file = &export.file;
    if crate::env_files::is_pipe(file) {
        return Err(KeynookError::with_hint(
            format!("{} is a file Keynook serves.", file.display()),
            "It already holds these values while keynook env-file is on. Export somewhere else with --to.",
        ));
    }
    if !replace && std::fs::symlink_metadata(file).is_ok() {
        return Err(KeynookError::with_hint(
            format!("{} is already there.", file.display()),
            "Replace it with --force, or export somewhere else with --to.",
        ));
    }
    // First, so the file is never there for git to pick up.
    crate::git_exclude::exclude(file).map_err(|error| {
        KeynookError::with_hint(
            format!("Couldn't keep {} out of git: {error}", file.display()),
            "Nothing was written. Export outside the repository with --to.",
        )
    })?;
    let text = crate::env_files::render(&export.values);
    write_private_to(file, text.as_bytes())
        .map_err(|error| KeynookError::new(format!("Couldn't write {}: {error}", file.display())))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::paths::KeynookEnvironment;
    use crate::store::MemoryStore;

    fn keynook(home: &Path) -> Keynook {
        Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(MemoryStore::with(&[
                ("OPENAI_API_KEY", "sk-own-1234567890"),
                ("GH_TOKEN", "ghp-own-1234567890"),
            ])),
            store_name: "test store",
        }
    }

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    fn project(home: &Path, folder: &str) -> Project {
        let root = home.join(folder);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".env.example"), "OPENAI_API_KEY=\n").unwrap();
        Project::find(&root)
    }

    #[test]
    fn some_or_all_of_your_keys_go_to_one_file() {
        let home = tempfile::tempdir().unwrap();
        let k = keynook(home.path());
        let out = home.path().join("out");
        let some = Selection {
            keys: Some(Keys::Named(vec![name("GH_TOKEN")])),
            profiles: Vec::new(),
        };
        let exports = k.exports(&some, &out).unwrap();
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0].file, out.join(KEYS_FILE));
        assert_eq!(exports[0].names(), vec![name("GH_TOKEN")]);
        let all = Selection {
            keys: Some(Keys::All),
            profiles: Vec::new(),
        };
        assert_eq!(k.exports(&all, &out).unwrap()[0].values.len(), 2);
        let missing = Selection {
            keys: Some(Keys::Named(vec![name("NOT_THERE")])),
            profiles: Vec::new(),
        };
        assert!(k.exports(&missing, &out).is_err());
    }

    #[test]
    fn a_profile_exports_what_its_served_file_holds_and_stays_out_of_git() {
        let home = tempfile::tempdir().unwrap();
        let k = keynook(home.path());
        let shop = project(home.path(), "shop");
        let qa = EnvName::new("qa").unwrap();
        k.add_to_environment(
            &shop,
            &qa,
            &name("OPENAI_API_KEY"),
            &SecretValue::new("sk-qa-1234567890").unwrap(),
            false,
        )
        .unwrap();
        let selection = Selection {
            keys: None,
            profiles: vec![(shop.clone(), qa.clone())],
        };
        let exports = k.exports(&selection, &shop.root).unwrap();
        assert_eq!(exports[0].file, shop.root.join(".env.qa"));
        write(&exports[0], false).unwrap();
        let text = std::fs::read_to_string(shop.root.join(".env.qa")).unwrap();
        assert_eq!(text, "OPENAI_API_KEY=\"sk-qa-1234567890\"\n");
        let exclude = std::fs::read_to_string(shop.root.join(".git/info/exclude")).unwrap();
        assert!(exclude.lines().any(|line| line == "/.env.qa"));
        assert!(
            write(&exports[0], false).is_err(),
            "never replaced by accident"
        );
        write(&exports[0], true).unwrap();
    }

    #[test]
    fn an_export_git_would_pick_up_is_not_written() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        // A folder where the list should be: it can't be read or added to.
        std::fs::create_dir_all(root.join(".git/info/exclude")).unwrap();
        let export = Export {
            file: root.join(KEYS_FILE),
            values: vec![(
                name("A_KEY"),
                SecretValue::new("sk-own-1234567890").unwrap(),
            )],
        };
        assert!(write(&export, false).is_err());
        assert!(!export.file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_export_leaves_the_projects_folder_as_open_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        let export = Export {
            file: root.join(KEYS_FILE),
            values: Vec::new(),
        };
        write(&export, false).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&root), mode(&export.file)), (0o755, 0o600));
    }

    #[test]
    fn profiles_of_several_projects_each_get_a_folder() {
        let home = tempfile::tempdir().unwrap();
        let k = keynook(home.path());
        let dev = EnvName::new("dev").unwrap();
        let shop = project(home.path(), "shop");
        let api = project(home.path(), "api");
        for project in [&shop, &api] {
            k.create_environment(project, &dev).unwrap();
        }
        let out = home.path().join("out");
        let selection = Selection {
            keys: None,
            profiles: vec![(shop, dev.clone()), (api, dev)],
        };
        let files: Vec<PathBuf> = k
            .exports(&selection, &out)
            .unwrap()
            .into_iter()
            .map(|export| export.file)
            .collect();
        assert_eq!(
            files,
            vec![out.join("shop/.env.dev"), out.join("api/.env.dev")]
        );
    }
}
