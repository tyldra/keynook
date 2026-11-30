use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{KeynookError, Result};
use crate::private_files::{make_private_directory, write_private};
use crate::{KeyName, KeyScope};

/// One key and where it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: KeyName,
    pub scope: KeyScope,
}

impl Entry {
    pub fn new(name: KeyName, scope: KeyScope) -> Self {
        Self { name, scope }
    }
}

/// A line Keynook can't read as a key name and scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contents {
    pub entries: Vec<Entry>,
    pub problems: Vec<Problem>,
}

impl Contents {
    pub fn names(&self) -> Vec<KeyName> {
        self.entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }
}

/// The keys Keynook manages, one per line in `~/.config/keynook/keys`: a name, then its scope
/// when that isn't `everywhere`. The same file the Swift version reads and writes.
///
/// The secret store holds the values; this file says which names are Keynook's, where each
/// goes, and keeps their order. Every change goes through `update`, which holds a lock so two
/// Keynook processes can't lose each other's edits.
#[derive(Debug, Clone)]
pub struct Registry {
    pub file: PathBuf,
}

impl Registry {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into() }
    }

    pub fn load(&self) -> Result<Contents> {
        match fs::read_to_string(&self.file) {
            Ok(text) => Ok(parse(&text)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Contents::default()),
            Err(error) => Err(KeynookError::new(format!(
                "Couldn't read {}: {error}",
                self.file.display()
            ))),
        }
    }

    /// Applies `change` to the entries under an exclusive lock and saves the result.
    pub fn update<T>(&self, change: impl FnOnce(&mut Vec<Entry>) -> Result<T>) -> Result<T> {
        let directory = self.file.parent().unwrap_or(Path::new("."));
        make_private_directory(directory).map_err(|error| {
            KeynookError::new(format!("Couldn't create {}: {error}", directory.display()))
        })?;
        let name = self
            .file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("keys");
        let lock_path = directory.join(format!(".{name}.lock"));
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|error| {
                KeynookError::new(format!("Couldn't open {}: {error}", lock_path.display()))
            })?;
        lock.lock().map_err(|error| {
            KeynookError::new(format!("Couldn't lock {}: {error}", lock_path.display()))
        })?;
        let mut contents = self.load()?;
        if !contents.problems.is_empty() {
            let lines: Vec<String> = contents
                .problems
                .iter()
                .map(|problem| format!("line {}: {}", problem.line, problem.reason))
                .collect();
            return Err(KeynookError::with_hint(
                format!(
                    "{} has lines Keynook can't read ({}).",
                    self.file.display(),
                    lines.join("; ")
                ),
                "Fix or delete those lines, then try again.",
            ));
        }
        let before = contents.entries.clone();
        let output = change(&mut contents.entries)?;
        if contents.entries != before {
            write_private(&self.file, render(&contents.entries).as_bytes()).map_err(|error| {
                KeynookError::new(format!("Couldn't save {}: {error}", self.file.display()))
            })?;
        }
        drop(lock);
        Ok(output)
    }
}

pub fn parse(text: &str) -> Contents {
    let mut contents = Contents::default();
    for (index, raw) in text.split('\n').enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let fields: Vec<&str> = line
            .split([' ', '\t'])
            .filter(|field| !field.is_empty())
            .collect();
        let name = match KeyName::new(fields[0]) {
            Ok(name) => name,
            Err(error) => {
                contents.problems.push(Problem {
                    line: number,
                    reason: error.to_string(),
                });
                continue;
            }
        };
        if fields.len() > 2 {
            contents.problems.push(Problem {
                line: number,
                reason: "expected a name and at most a scope".into(),
            });
            continue;
        }
        let mut scope = KeyScope::Everywhere;
        if let Some(raw_scope) = fields.get(1) {
            match raw_scope.parse() {
                Ok(parsed) => scope = parsed,
                Err(()) => {
                    let known: Vec<&str> = KeyScope::ALL.iter().map(|scope| scope.raw()).collect();
                    contents.problems.push(Problem {
                        line: number,
                        reason: format!(
                            "{raw_scope} isn't a scope; use one of {}",
                            known.join(", ")
                        ),
                    });
                    continue;
                }
            }
        }
        if !contents.entries.iter().any(|entry| entry.name == name) {
            contents.entries.push(Entry { name, scope });
        }
    }
    contents
}

pub fn render(entries: &[Entry]) -> String {
    let mut text = String::from(
        "# Keynook keys, one per line: a name, then its scope (shells or on-demand) when it\n\
         # doesn't go everywhere. The values live in your system's secret store.\n\
         # Change this list with keynook add, scope, rename and remove; comments here aren't kept.\n",
    );
    for entry in entries {
        if entry.scope == KeyScope::Everywhere {
            text.push_str(&format!("{}\n", entry.name));
        } else {
            text.push_str(&format!("{} {}\n", entry.name, entry.scope));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    #[test]
    fn a_missing_file_is_an_empty_registry() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            Registry::new(directory.path().join("keys")).load().unwrap(),
            Contents::default()
        );
    }

    #[test]
    fn parse_skips_comments_and_duplicates_and_reports_bad_lines() {
        let contents = parse("# header\n\nGH_TOKEN\n  EXA_API_KEY \nGH_TOKEN\ngh-token\n");
        assert_eq!(
            contents.names(),
            vec![name("GH_TOKEN"), name("EXA_API_KEY")]
        );
        assert_eq!(
            contents.problems.iter().map(|p| p.line).collect::<Vec<_>>(),
            vec![6]
        );
    }

    #[test]
    fn update_saves_in_order_and_creates_the_folder_privately() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("config/keys");
        let registry = Registry::new(&file);
        registry
            .update(|entries| {
                entries.push(Entry::new(name("B_KEY"), KeyScope::Everywhere));
                entries.push(Entry::new(name("A_KEY"), KeyScope::Everywhere));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            registry.load().unwrap().names(),
            vec![name("B_KEY"), name("A_KEY")]
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let folder = fs::metadata(file.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            let saved = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!((folder, saved), (0o700, 0o600));
        }
    }

    #[cfg(unix)]
    #[test]
    fn update_tightens_a_folder_others_can_read() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("config");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        Registry::new(folder.join("keys"))
            .update(|entries| {
                entries.push(Entry::new(name("A_KEY"), KeyScope::Everywhere));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn update_refuses_to_rewrite_a_file_with_bad_lines() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("keys");
        fs::write(&file, "GH_TOKEN\nnot valid\n").unwrap();
        let result = Registry::new(&file).update(|entries| {
            entries.push(Entry::new(name("NEW_KEY"), KeyScope::Everywhere));
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "GH_TOKEN\nnot valid\n");
    }

    #[test]
    fn scopes_follow_the_name_and_round_trip() {
        let contents =
            parse("A_KEY\nB_KEY shells\nC_KEY\ton-demand\nD_KEY nowhere\nE_KEY shells extra\n");
        assert_eq!(
            contents.entries,
            vec![
                Entry::new(name("A_KEY"), KeyScope::Everywhere),
                Entry::new(name("B_KEY"), KeyScope::Shells),
                Entry::new(name("C_KEY"), KeyScope::OnDemand),
            ]
        );
        assert_eq!(
            contents.problems.iter().map(|p| p.line).collect::<Vec<_>>(),
            vec![4, 5]
        );
        assert_eq!(parse(&render(&contents.entries)).entries, contents.entries);
        assert!(render(&contents.entries).ends_with("A_KEY\nB_KEY shells\nC_KEY on-demand\n"));
    }
}
