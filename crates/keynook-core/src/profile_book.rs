use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::KeyName;
use crate::error::{KeynookError, Result};
use crate::private_files::{make_private_directory, write_private};
use crate::project::Profile;

/// A key that holds one profile's value of a name: with `prod` on, `key` fills `fills`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub key: KeyName,
    pub fills: KeyName,
    pub profile: Profile,
}

/// The profiles the person keeps, and the keys they put in each. A key joins a profile only
/// when the person puts it there; its name alone never does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileBook {
    pub profiles: Vec<Profile>,
    pub members: Vec<Member>,
}

impl ProfileBook {
    /// What a person starts with: dev and prod, plus `extra` (a profile already in use). Keys
    /// that already filled a name under one of them, by ending in its suffix, stay in it: the
    /// one time a name decides.
    pub fn starting(names: &[KeyName], extra: &[Profile]) -> Self {
        let mut book = Self::default();
        for profile in [Profile::dev(), Profile::prod()].iter().chain(extra) {
            if !book.has(profile) {
                book.profiles.push(profile.clone());
            }
        }
        for name in names {
            for profile in &book.profiles {
                if let Some(fills) = profile.base(name) {
                    book.members.push(Member {
                        key: name.clone(),
                        fills,
                        profile: profile.clone(),
                    });
                    break;
                }
            }
        }
        book
    }

    pub fn has(&self, profile: &Profile) -> bool {
        self.profiles.contains(profile)
    }

    /// The profile `key` holds a value for, and the name it fills.
    pub fn member(&self, key: &KeyName) -> Option<&Member> {
        self.members.iter().find(|m| &m.key == key)
    }

    /// The key that fills `fills` while `profile` is on.
    pub fn key_for(&self, fills: &KeyName, profile: &Profile) -> Option<&KeyName> {
        self.members
            .iter()
            .find(|m| &m.fills == fills && &m.profile == profile)
            .map(|m| &m.key)
    }

    pub fn members_of<'a>(&'a self, profile: &'a Profile) -> impl Iterator<Item = &'a Member> {
        self.members.iter().filter(move |m| &m.profile == profile)
    }

    /// Adds a profile at the end; an existing one is an error.
    pub fn create(&mut self, profile: &Profile) -> Result<()> {
        if self.has(profile) {
            return Err(KeynookError::new(format!(
                "There's already a profile called {profile}."
            )));
        }
        self.profiles.push(profile.clone());
        Ok(())
    }

    /// Renames a profile in place, keeping its keys in it.
    pub fn rename(&mut self, old: &Profile, new: &Profile) -> Result<()> {
        self.require(old)?;
        if old == new {
            return Ok(());
        }
        if self.has(new) {
            return Err(KeynookError::new(format!(
                "There's already a profile called {new}."
            )));
        }
        for profile in &mut self.profiles {
            if profile == old {
                *profile = new.clone();
            }
        }
        for member in &mut self.members {
            if &member.profile == old {
                member.profile = new.clone();
            }
        }
        Ok(())
    }

    /// Removes a profile; its keys stay, as keys of their own. Returns those keys.
    pub fn delete(&mut self, profile: &Profile) -> Result<Vec<KeyName>> {
        self.require(profile)?;
        self.profiles.retain(|p| p != profile);
        let released = self.members_of(profile).map(|m| m.key.clone()).collect();
        self.members.retain(|m| &m.profile != profile);
        Ok(released)
    }

    /// Makes `key` the `profile` value of `fills`, replacing what it was before.
    pub fn put(&mut self, key: &KeyName, fills: &KeyName, profile: &Profile) -> Result<()> {
        self.require(profile)?;
        if key == fills {
            return Err(KeynookError::new(format!(
                "{key} can't fill itself. Give the name it fills, like {}.",
                profile
                    .base(key)
                    .map_or_else(|| "API_KEY".to_owned(), |b| b.to_string())
            )));
        }
        if let Some(other) = self.key_for(fills, profile)
            && other != key
        {
            return Err(KeynookError::with_hint(
                format!("{other} already fills {fills} in {profile}."),
                format!("Take it out first with: keynook profiles take {other}"),
            ));
        }
        self.members.retain(|m| &m.key != key);
        self.members.push(Member {
            key: key.clone(),
            fills: fills.clone(),
            profile: profile.clone(),
        });
        Ok(())
    }

    /// Takes `key` out of its profile; returns whether it was in one.
    pub fn take(&mut self, key: &KeyName) -> bool {
        let before = self.members.len();
        self.members.retain(|m| &m.key != key);
        self.members.len() != before
    }

    /// Follows a key to its new name.
    pub fn renamed_key(&mut self, old: &KeyName, new: &KeyName) {
        for member in &mut self.members {
            if &member.key == old {
                member.key = new.clone();
            }
        }
    }

    fn require(&self, profile: &Profile) -> Result<()> {
        if self.has(profile) {
            return Ok(());
        }
        Err(KeynookError::with_hint(
            format!("There's no profile called {profile}."),
            format!("Make it with: keynook profiles new {profile}"),
        ))
    }
}

#[derive(Serialize, Deserialize)]
struct StoredMember {
    key: String,
    fills: String,
    profile: String,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredBook {
    profiles: Vec<String>,
    #[serde(default)]
    keys: Vec<StoredMember>,
}

/// `profiles.json` next to the registry. Until it exists, `ProfileBook::starting` stands in
/// for it, and the first change saves it.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    pub file: PathBuf,
}

impl ProfileStore {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("profiles.json"),
        }
    }

    /// The saved book, or the starting one when there's none yet. `names` gives the registered
    /// keys, read only when the file is missing.
    pub fn load(
        &self,
        names: impl FnOnce() -> Result<Vec<KeyName>>,
        extra: &[Profile],
    ) -> Result<ProfileBook> {
        match fs::read(&self.file) {
            Ok(data) => self.parse(&data),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Ok(ProfileBook::starting(&names()?, extra))
            }
            Err(error) => Err(KeynookError::new(format!(
                "Couldn't read {}: {error}",
                self.file.display()
            ))),
        }
    }

    /// Applies `change` under an exclusive lock and saves the result.
    pub fn update<T>(
        &self,
        names: impl FnOnce() -> Result<Vec<KeyName>>,
        extra: &[Profile],
        change: impl FnOnce(&mut ProfileBook) -> Result<T>,
    ) -> Result<T> {
        let directory = self.file.parent().unwrap_or(Path::new("."));
        make_private_directory(directory).map_err(|error| {
            KeynookError::new(format!("Couldn't create {}: {error}", directory.display()))
        })?;
        let lock_path = directory.join(".profiles.json.lock");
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
        let existed = self.file.exists();
        let mut book = self.load(names, extra)?;
        let before = book.clone();
        let output = change(&mut book)?;
        if book != before || !existed {
            self.save(&book)?;
        }
        drop(lock);
        Ok(output)
    }

    fn save(&self, book: &ProfileBook) -> Result<()> {
        let stored = StoredBook {
            profiles: book.profiles.iter().map(|p| p.name().to_owned()).collect(),
            keys: book
                .members
                .iter()
                .map(|m| StoredMember {
                    key: m.key.to_string(),
                    fills: m.fills.to_string(),
                    profile: m.profile.name().to_owned(),
                })
                .collect(),
        };
        let mut data = serde_json::to_vec_pretty(&stored)
            .map_err(|error| KeynookError::new(format!("Couldn't write profiles: {error}")))?;
        data.push(b'\n');
        write_private(&self.file, &data).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", self.file.display()))
        })
    }

    /// Reads the file, keeping what makes sense: a member whose profile is gone, or whose
    /// names aren't key names, is left out.
    fn parse(&self, data: &[u8]) -> Result<ProfileBook> {
        let stored: StoredBook = serde_json::from_slice(data).map_err(|error| {
            KeynookError::with_hint(
                format!("Couldn't read {}: {error}", self.file.display()),
                "Fix the file, or delete it to start again from dev and prod.",
            )
        })?;
        let mut book = ProfileBook::default();
        for raw in stored.profiles {
            if let Ok(profile) = Profile::new(&raw)
                && !book.has(&profile)
            {
                book.profiles.push(profile);
            }
        }
        for member in stored.keys {
            let (Ok(key), Ok(fills), Ok(profile)) = (
                KeyName::new(&member.key),
                KeyName::new(&member.fills),
                Profile::new(&member.profile),
            ) else {
                continue;
            };
            if book.has(&profile)
                && book.member(&key).is_none()
                && book.key_for(&fills, &profile).is_none()
            {
                book.members.push(Member {
                    key,
                    fills,
                    profile,
                });
            }
        }
        Ok(book)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    fn profile(raw: &str) -> Profile {
        Profile::new(raw).unwrap()
    }

    #[test]
    fn the_start_keeps_keys_that_already_filled_a_name() {
        let names = [
            name("DB_URL_DEV"),
            name("DB_URL_PROD"),
            name("OPENAI_API_KEY"),
            name("A_STAGING"),
        ];
        let book = ProfileBook::starting(&names, &[profile("staging")]);
        assert_eq!(
            book.profiles,
            [profile("dev"), profile("prod"), profile("staging")]
        );
        assert_eq!(
            book.key_for(&name("DB_URL"), &profile("prod")),
            Some(&name("DB_URL_PROD"))
        );
        assert_eq!(
            book.key_for(&name("A"), &profile("staging")),
            Some(&name("A_STAGING"))
        );
        assert!(book.member(&name("OPENAI_API_KEY")).is_none());
    }

    #[test]
    fn a_key_joins_only_when_put_and_leaves_when_taken() {
        let mut book = ProfileBook::starting(&[], &[]);
        assert!(book.member(&name("API_KEY_21ST_DEV")).is_none());
        book.put(
            &name("API_KEY_21ST_DEV"),
            &name("API_KEY_21ST"),
            &profile("dev"),
        )
        .unwrap();
        assert_eq!(
            book.key_for(&name("API_KEY_21ST"), &profile("dev")),
            Some(&name("API_KEY_21ST_DEV"))
        );
        // One key per name and profile.
        assert!(
            book.put(&name("OTHER"), &name("API_KEY_21ST"), &profile("dev"))
                .is_err()
        );
        assert!(book.put(&name("A"), &name("A"), &profile("dev")).is_err());
        assert!(book.put(&name("A_QA"), &name("A"), &profile("qa")).is_err());
        assert!(book.take(&name("API_KEY_21ST_DEV")));
        assert!(!book.take(&name("API_KEY_21ST_DEV")));
    }

    #[test]
    fn renaming_keeps_the_keys_and_deleting_lets_them_go() {
        let mut book = ProfileBook::starting(&[name("DB_URL_DEV")], &[]);
        book.create(&profile("qa")).unwrap();
        assert!(book.create(&profile("qa")).is_err());
        book.rename(&profile("dev"), &profile("local")).unwrap();
        assert!(book.rename(&profile("local"), &profile("prod")).is_err());
        assert_eq!(
            book.key_for(&name("DB_URL"), &profile("local")),
            Some(&name("DB_URL_DEV"))
        );
        assert_eq!(
            book.delete(&profile("local")).unwrap(),
            [name("DB_URL_DEV")]
        );
        assert!(book.members.is_empty() && !book.has(&profile("local")));
        assert!(book.delete(&profile("local")).is_err());
    }

    #[test]
    fn the_file_is_written_on_the_first_change_and_read_back() {
        let directory = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(directory.path());
        let names = || Ok(vec![name("DB_URL_DEV")]);
        assert!(!store.file.exists());
        store
            .update(names, &[], |book| book.create(&profile("qa")))
            .unwrap();
        // Once saved, a new _DEV key doesn't join by its name.
        let book = store
            .load(
                || Ok(vec![name("DB_URL_DEV"), name("API_KEY_21ST_DEV")]),
                &[],
            )
            .unwrap();
        assert_eq!(
            book.profiles,
            [profile("dev"), profile("prod"), profile("qa")]
        );
        assert!(book.member(&name("DB_URL_DEV")).is_some());
        assert!(book.member(&name("API_KEY_21ST_DEV")).is_none());
    }

    #[test]
    fn a_broken_file_is_an_error_and_odd_entries_are_skipped() {
        let directory = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(directory.path());
        fs::write(&store.file, "{").unwrap();
        assert!(store.load(|| Ok(vec![]), &[]).is_err());
        fs::write(
            &store.file,
            r#"{"profiles": ["dev", "Bad Name"], "keys": [{"key": "A_DEV", "fills": "A", "profile": "dev"}, {"key": "B_X", "fills": "B", "profile": "x"}]}"#,
        )
        .unwrap();
        let book = store.load(|| Ok(vec![]), &[]).unwrap();
        assert_eq!(book.profiles, [profile("dev")]);
        assert_eq!(book.members.len(), 1);
    }
}
