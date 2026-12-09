//! The one owner of Keynook's rules: keys in the store, projects and what they need, and
//! whether a project may read its keys now.

use std::collections::BTreeSet;
use std::sync::Arc;

use time::OffsetDateTime;

use crate::approval::{Approval, Approver, Request};
use crate::error::{KeynookError, Result};
use crate::grants::Grants;
use crate::needs::{self, Need};
use crate::paths::KeynookEnvironment;
use crate::private_files::write_private;
use crate::project::{Project, ProjectBook, ProjectEntry};
use crate::settings::{Settings, SettingsFile};
use crate::shared::SharedKeys;
use crate::store::{SecretStore, read_all};
use crate::{KeyName, SecretValue};

pub struct Keynook {
    pub environment: KeynookEnvironment,
    pub store: Arc<dyn SecretStore>,
    pub approver: Arc<dyn Approver>,
    /// What the store is called here: "Keychain", "Secret Service", "Credential Manager".
    pub store_name: &'static str,
}

/// A project, what it needs and which keys are there.
#[derive(Debug, Clone)]
pub struct Plan {
    pub project: Project,
    pub entry: ProjectEntry,
    pub needs: Vec<NeedState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedState {
    pub need: Need,
    /// Whether the key that fills it is in the store.
    pub present: bool,
}

impl Plan {
    /// Needs whose key is in the store.
    pub fn filled(&self) -> impl Iterator<Item = &Need> {
        self.needs.iter().filter(|n| n.present).map(|n| &n.need)
    }

    /// Secret-looking needs with no key: worth telling people about.
    pub fn missing(&self) -> impl Iterator<Item = &Need> {
        self.needs
            .iter()
            .filter(|n| !n.present && n.need.looks_secret())
            .map(|n| &n.need)
    }
}

/// Whether a project may read its keys now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// Yes: until this time, or with approval turned off, without a time.
    Granted(Option<OffsetDateTime>),
    Denied,
    /// No one could be asked; the text says why.
    Unavailable(String),
}

impl Keynook {
    pub fn projects(&self) -> ProjectBook {
        ProjectBook::new(&self.environment.config_directory)
    }

    pub fn grants(&self) -> Grants {
        Grants::new(&self.environment.config_directory)
    }

    pub fn settings_file(&self) -> SettingsFile {
        SettingsFile::new(&self.environment.config_directory)
    }

    /// Which keys are shared with every program.
    pub fn shared_keys(&self) -> SharedKeys {
        SharedKeys::new(&self.environment.config_directory)
    }

    /// The shared keys that are still stored, with their values.
    pub fn shared_values(&self) -> Result<Vec<(KeyName, SecretValue)>> {
        let names: Vec<KeyName> = self.shared_keys().load().into_iter().collect();
        Ok(read_all(self.store.as_ref(), &names)?
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
            .collect())
    }

    /// Whether the full-screen view has greeted this person. The mark lives in Keynook's
    /// folder, which `uninstall` removes, so a fresh install greets again.
    pub fn welcomed(&self) -> bool {
        self.welcome_mark().exists()
    }

    pub fn mark_welcomed(&self) -> Result<()> {
        write_private(&self.welcome_mark(), b"")
            .map_err(|error| KeynookError::new(format!("Couldn't save the welcome mark: {error}")))
    }

    fn welcome_mark(&self) -> std::path::PathBuf {
        self.environment.config_directory.join("welcomed")
    }

    pub fn settings(&self) -> Settings {
        self.settings_file().load()
    }

    /// Every key in the store, by name. Items whose names aren't key names are left out.
    pub fn keys(&self) -> Result<Vec<KeyName>> {
        let mut names: Vec<KeyName> = self
            .store
            .stored_names()?
            .iter()
            .filter_map(|name| KeyName::new(name).ok())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        names.sort();
        Ok(names)
    }

    pub fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        self.store.value(name)
    }

    /// Stores a key. Without `replace`, an existing key is an error.
    pub fn add(&self, name: &KeyName, value: &SecretValue, replace: bool) -> Result<()> {
        if !replace && self.store.value(name)?.is_some() {
            return Err(KeynookError::with_hint(
                format!("{name} is already in the {}.", self.store_name),
                format!("Replace its value with: keynook set {name}"),
            ));
        }
        self.store.set_value(value, name)
    }

    /// Renames a key, keeping its value, and points every project that used it at the new
    /// name.
    pub fn rename(&self, old: &KeyName, new: &KeyName) -> Result<()> {
        let value = self
            .store
            .value(old)?
            .ok_or_else(|| missing(old, self.store_name))?;
        if self.store.value(new)?.is_some() {
            return Err(KeynookError::new(format!(
                "{new} is already in the {}; remove it first.",
                self.store_name
            )));
        }
        self.store.set_value(&value, new)?;
        self.store.remove_value(old)?;
        let book = self.projects();
        for (file, mut entry) in book.all() {
            let mut changed = false;
            for key in entry.bindings.values_mut() {
                if key == old {
                    *key = new.clone();
                    changed = true;
                }
            }
            if changed {
                book.rewrite(&file, &entry)?;
            }
        }
        let shared = self.shared_keys();
        let mut keys = shared.load();
        if keys.remove(old) {
            keys.insert(new.clone());
            shared.save(&keys)?;
        }
        Ok(())
    }

    /// Deletes a key. Returns false when there was none.
    /// Deletes a key; a shared one stops being shared.
    pub fn remove(&self, name: &KeyName) -> Result<bool> {
        let removed = self.store.remove_value(name)?;
        let shared = self.shared_keys();
        let mut keys = shared.load();
        if keys.remove(name) {
            shared.save(&keys)?;
        }
        Ok(removed)
    }

    /// What `project` needs, and which keys are there.
    pub fn plan(&self, project: &Project) -> Result<Plan> {
        let entry = self.projects().load(project)?;
        let stored: BTreeSet<KeyName> = self.keys()?.into_iter().collect();
        let needs = needs::needs(&project.root, &entry)
            .into_iter()
            .map(|need| NeedState {
                present: stored.contains(&need.key),
                need,
            })
            .collect();
        Ok(Plan {
            project: project.clone(),
            entry,
            needs,
        })
    }

    /// Asks, when needed, whether `plan`'s project may read its keys, and records a yes as a
    /// grant. `command` is shown in the prompt.
    pub fn access(&self, plan: &Plan, command: Option<&str>, now: OffsetDateTime) -> Access {
        let settings = self.settings();
        if !settings.approval {
            return Access::Granted(None);
        }
        let grants = self.grants();
        if let Some(until) = grants.active(&plan.project.id, now) {
            return Access::Granted(Some(until));
        }
        let keys = plan.filled().count();
        if keys == 0 {
            return Access::Granted(None);
        }
        self.ask(plan, command, keys, settings.grant_minutes, now)
    }

    /// Asks for a grant of `minutes` now, whatever grant there is.
    pub fn allow(&self, plan: &Plan, minutes: u32, now: OffsetDateTime) -> Access {
        if !self.settings().approval {
            return Access::Granted(None);
        }
        let keys = plan.filled().count().max(1);
        self.ask(plan, None, keys, minutes, now)
    }

    fn ask(
        &self,
        plan: &Plan,
        command: Option<&str>,
        keys: usize,
        minutes: u32,
        now: OffsetDateTime,
    ) -> Access {
        let request = Request {
            project: plan.project.name(),
            command: command.map(str::to_owned),
            keys,
            minutes,
        };
        match self.approver.approve(&request) {
            Approval::Approved => {
                let until = crate::approval::grant_end(now, minutes);
                // A grant that couldn't be saved still lets this command run; the next one asks again.
                let _ = self.grants().grant(&plan.project.id, until, now);
                Access::Granted(Some(until))
            }
            Approval::Denied => Access::Denied,
            Approval::Unavailable(reason) => Access::Unavailable(reason),
        }
    }

    /// The values for `plan`'s filled needs, under the names the program reads.
    pub fn values(&self, plan: &Plan) -> Result<Vec<(KeyName, SecretValue)>> {
        let needs: Vec<&Need> = plan.filled().collect();
        let keys: Vec<KeyName> = needs.iter().map(|need| need.key.clone()).collect();
        Ok(needs
            .iter()
            .zip(read_all(self.store.as_ref(), &keys)?)
            .filter_map(|(need, (_, value))| Some((need.name.clone(), value?)))
            .collect())
    }

    /// Adds `name` to what `project` needs, or takes it out.
    pub fn need(&self, project: &Project, name: &KeyName, wanted: bool) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        let listed = needs::discover(&project.root).contains_key(name);
        if wanted {
            entry.removed.remove(name);
            if !listed {
                entry.added.insert(name.clone());
            }
        } else {
            entry.added.remove(name);
            entry.bindings.remove(name);
            if listed {
                entry.removed.insert(name.clone());
            }
        }
        book.save(project, &entry)
    }

    /// Fills `name` in `project` from `key`; the same name undoes it.
    pub fn bind(&self, project: &Project, name: &KeyName, key: &KeyName) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        if name == key {
            entry.bindings.remove(name);
        } else {
            entry.bindings.insert(name.clone(), key.clone());
        }
        entry.removed.remove(name);
        if !needs::discover(&project.root).contains_key(name) {
            entry.added.insert(name.clone());
        }
        book.save(project, &entry)
    }
}

fn missing(name: &KeyName, store: &str) -> KeynookError {
    KeynookError::with_hint(
        format!("There's no {name} in the {store}."),
        format!("Add it with: keynook add {name}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::FixedApprover;
    use crate::store::MemoryStore;
    use time::Duration;

    /// A Keynook with approval turned on, as the tests of asking need.
    fn keynook(home: &std::path::Path, store: MemoryStore, approval: Approval) -> Keynook {
        let keynook = Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(store),
            approver: Arc::new(FixedApprover(approval)),
            store_name: "test store",
        };
        let mut settings = keynook.settings();
        settings.approval = true;
        keynook.settings_file().save(&settings).unwrap();
        keynook
    }

    #[test]
    fn approval_starts_off() {
        let home = tempfile::tempdir().unwrap();
        let keynook = Keynook {
            environment: KeynookEnvironment::new(|_| None, home.path().to_owned()),
            store: Arc::new(MemoryStore::default()),
            approver: Arc::new(FixedApprover(Approval::Denied)),
            store_name: "test store",
        };
        assert!(!keynook.settings().approval);
    }

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    #[test]
    fn a_project_gets_its_keys_only_after_approval() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.example"),
            "OPENAI_API_KEY=\nGH_TOKEN=\nPORT=\n",
        )
        .unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("OPENAI_API_KEY", "sk-1234567890"), ("OTHER", "x")]),
            Approval::Approved,
        );
        let plan = k.plan(&Project::find(&root)).unwrap();
        assert_eq!(
            plan.filled().map(|n| n.name.as_str()).collect::<Vec<_>>(),
            vec!["OPENAI_API_KEY"]
        );
        assert_eq!(
            plan.missing().map(|n| n.name.as_str()).collect::<Vec<_>>(),
            vec!["GH_TOKEN"]
        );
        let Access::Granted(Some(until)) = k.access(&plan, Some("npm start"), now()) else {
            panic!("approved")
        };
        assert_eq!(until, now() + Duration::minutes(15));
        let values = k.values(&plan).unwrap();
        assert_eq!(values.len(), 1, "only what the project needs, never OTHER");

        // The grant answers the next command without asking.
        let refusing = Keynook {
            approver: Arc::new(FixedApprover(Approval::Denied)),
            ..k
        };
        assert_eq!(
            refusing.access(&plan, None, now()),
            Access::Granted(Some(until))
        );
        assert_eq!(refusing.access(&plan, None, until), Access::Denied);
    }

    #[test]
    fn an_approval_until_revoked_answers_until_revoked() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".env.example"), "A_KEY=\n").unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("A_KEY", "value-12345")]),
            Approval::Approved,
        );
        let mut settings = k.settings();
        settings.grant_minutes = crate::settings::UNTIL_REVOKED;
        k.settings_file().save(&settings).unwrap();
        let plan = k.plan(&Project::find(&root)).unwrap();
        assert!(matches!(
            k.access(&plan, None, now()),
            Access::Granted(Some(_))
        ));
        let refusing = Keynook {
            approver: Arc::new(FixedApprover(Approval::Denied)),
            ..k
        };
        let years_later = now() + Duration::days(10 * 365);
        assert!(
            matches!(
                refusing.access(&plan, None, years_later),
                Access::Granted(Some(_))
            ),
            "years later it still doesn't ask"
        );
        refusing.grants().revoke(None, years_later).unwrap();
        assert_eq!(refusing.access(&plan, None, years_later), Access::Denied);
    }

    #[test]
    fn approval_off_never_asks() {
        let home = tempfile::tempdir().unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("A_KEY", "value-12345")]),
            Approval::Unavailable("no".into()),
        );
        let mut settings = k.settings();
        settings.approval = false;
        k.settings_file().save(&settings).unwrap();
        std::fs::write(home.path().join(".env.example"), "A_KEY=\n").unwrap();
        let plan = k.plan(&Project::find(home.path())).unwrap();
        assert_eq!(k.access(&plan, None, now()), Access::Granted(None));
    }

    #[test]
    fn nobody_to_ask_means_no_keys() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".env.example"), "A_KEY=\n").unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("A_KEY", "value-12345")]),
            Approval::Unavailable("no screen".into()),
        );
        let plan = k.plan(&Project::find(home.path())).unwrap();
        assert_eq!(
            k.access(&plan, None, now()),
            Access::Unavailable("no screen".into())
        );
        assert!(k.grants().active(&plan.project.id, now()).is_none());
    }

    #[test]
    fn bindings_fill_a_name_from_another_key_and_follow_renames() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join(".env.example"), "OPENAI_API_KEY=\n").unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("OPENAI_WORK", "sk-work-123456")]),
            Approval::Approved,
        );
        let project = Project::find(home.path());
        k.bind(&project, &name("OPENAI_API_KEY"), &name("OPENAI_WORK"))
            .unwrap();
        k.rename(&name("OPENAI_WORK"), &name("OPENAI_JOB")).unwrap();
        let plan = k.plan(&project).unwrap();
        let values = k.values(&plan).unwrap();
        assert_eq!(values[0].0.as_str(), "OPENAI_API_KEY");
        assert_eq!(values[0].1.exposed(), "sk-work-123456");
        assert_eq!(
            plan.entry.key_for(&name("OPENAI_API_KEY")).as_str(),
            "OPENAI_JOB"
        );
    }

    #[test]
    fn adding_never_replaces_by_accident() {
        let home = tempfile::tempdir().unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("A_KEY", "old-value-1")]),
            Approval::Approved,
        );
        let value = SecretValue::new("new-value-1").unwrap();
        assert!(k.add(&name("A_KEY"), &value, false).is_err());
        k.add(&name("A_KEY"), &value, true).unwrap();
        assert_eq!(k.value(&name("A_KEY")).unwrap(), Some(value));
    }
}
