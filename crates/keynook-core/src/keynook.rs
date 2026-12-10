//! The one owner of Keynook's rules: keys in the store, projects and what they need, and
//! whether a project may read its keys now.

use std::collections::BTreeSet;
use std::sync::Arc;

use time::OffsetDateTime;

use crate::approval::{Approval, Approver, Request};
use crate::error::{KeynookError, Result};
use crate::grants::Grants;
use crate::needs::{self, Need, Source};
use crate::paths::KeynookEnvironment;
use crate::private_files::write_private;
use crate::project::{EnvName, Project, ProjectBook, ProjectEntry, ProjectId};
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
    /// The profile whose values come first, when the project has one.
    pub environment: Option<EnvName>,
    pub needs: Vec<NeedState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedState {
    pub need: Need,
    /// Whether the key that fills it is in the store.
    pub present: bool,
    /// Whether the plan's profile fills it, rather than your own key.
    pub in_environment: bool,
    /// Whether another of the project's profiles holds it, so this one should too.
    pub in_other_profile: bool,
}

impl NeedState {
    /// Whether it's a key worth listing and warning about: a name that reads like a secret,
    /// or one a profile of the project holds, such as REDIS_URL, rather than a setting.
    pub fn is_key(&self) -> bool {
        self.need.looks_secret() || self.in_other_profile
    }
}

impl Plan {
    /// Needs whose key is in the store.
    pub fn filled(&self) -> impl Iterator<Item = &Need> {
        self.needs.iter().filter(|n| n.present).map(|n| &n.need)
    }

    /// Keys it needs that have no value: worth telling people about.
    pub fn missing(&self) -> impl Iterator<Item = &NeedState> {
        self.needs.iter().filter(|n| !n.present && n.is_key())
    }

    /// The command that adds a missing key where it belongs: to the plan's profile when
    /// another profile holds it, else to your own keys.
    pub fn add_command(&self, state: &NeedState) -> String {
        match &self.environment {
            Some(environment) if state.in_other_profile => {
                format!("keynook add {} --profile {environment}", state.need.name)
            }
            _ => format!("keynook add {}", state.need.key),
        }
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
        self.store.set_value(value, name)?;
        self.refresh_shells()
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
        self.refresh_shells()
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
        self.refresh_shells()?;
        Ok(removed)
    }

    /// What `project` needs in its current profile, and which keys are there.
    pub fn plan(&self, project: &Project) -> Result<Plan> {
        self.plan_in(project, None)
    }

    /// What `project` needs in `profile` (its current one when none), and which keys
    /// fill it. A name the profile holds takes its value from there; any other name
    /// from your own key, so keys that are the same everywhere are stored once.
    pub fn plan_in(&self, project: &Project, environment: Option<&EnvName>) -> Result<Plan> {
        let entry = self.projects().load(project)?;
        let environment = match environment {
            Some(wanted) if entry.environments.contains(wanted) => Some(wanted.clone()),
            Some(wanted) => return Err(no_environment(project, wanted)),
            None => entry.current_environment(),
        };
        let listed = self.store.stored_names()?;
        let stored: BTreeSet<KeyName> = listed
            .iter()
            .filter_map(|name| KeyName::new(name).ok())
            .collect();
        let in_environment = environment
            .as_ref()
            .map(|env| names_under(&listed, &environment_scope(&project.id, env)))
            .unwrap_or_default();
        let in_other_profiles: BTreeSet<KeyName> = entry
            .environments
            .iter()
            .filter(|other| Some(*other) != environment.as_ref())
            .flat_map(|other| names_under(&listed, &environment_scope(&project.id, other)))
            .collect();
        let mut list = needs::needs(&project.root, &entry);
        for name in &in_environment {
            if !entry.removed.contains(name) && !list.iter().any(|need| &need.name == name) {
                list.push(Need {
                    name: name.clone(),
                    key: name.clone(),
                    source: Source::Environment,
                });
            }
        }
        list.sort_by(|a, b| a.name.cmp(&b.name));
        let needs = list
            .into_iter()
            .map(|need| {
                let here = in_environment.contains(&need.name);
                NeedState {
                    present: here || stored.contains(&need.key),
                    in_environment: here,
                    in_other_profile: !here && in_other_profiles.contains(&need.name),
                    need,
                }
            })
            .collect();
        Ok(Plan {
            project: project.clone(),
            entry,
            environment,
            needs,
        })
    }

    fn environment_store(&self, project: &Project, environment: &EnvName) -> Box<dyn SecretStore> {
        self.store
            .within(&environment_scope(&project.id, environment))
    }

    /// The projects the Profiles page lists: `here` first, with or without profiles, then
    /// every other project that has one, by name.
    pub fn profile_projects(&self, here: Option<&Project>) -> Result<Vec<(Project, ProjectEntry)>> {
        let book = self.projects();
        let mut others: Vec<(Project, ProjectEntry)> = book
            .all()
            .into_iter()
            .filter(|(_, entry)| !entry.environments.is_empty())
            .filter_map(|(_, entry)| {
                let project = Project {
                    id: entry.id.clone()?,
                    root: entry.root.clone()?,
                };
                here.is_none_or(|here| here.id != project.id)
                    .then_some((project, entry))
            })
            .collect();
        others.sort_by_cached_key(|(project, _)| (project.name(), project.root.clone()));
        let mut all = Vec::with_capacity(others.len() + 1);
        if let Some(here) = here {
            all.push((here.clone(), book.load(here)?));
        }
        all.extend(others);
        Ok(all)
    }

    /// The names stored in one of `project`'s profiles.
    pub fn environment_keys(
        &self,
        project: &Project,
        environment: &EnvName,
    ) -> Result<Vec<KeyName>> {
        let listed = self.store.stored_names()?;
        Ok(
            names_under(&listed, &environment_scope(&project.id, environment))
                .into_iter()
                .collect(),
        )
    }

    /// One value from a profile, for the full-screen view's hints.
    pub fn environment_value(
        &self,
        project: &Project,
        environment: &EnvName,
        name: &KeyName,
    ) -> Result<Option<SecretValue>> {
        self.environment_store(project, environment).value(name)
    }

    /// Several of your own values at once, read in parallel, for showing their hints.
    pub fn values_of(&self, names: &[KeyName]) -> Result<Vec<(KeyName, Option<SecretValue>)>> {
        read_all(self.store.as_ref(), names)
    }

    /// Several values from one of `project`'s profiles at once, read in parallel.
    pub fn environment_values(
        &self,
        project: &Project,
        environment: &EnvName,
        names: &[KeyName],
    ) -> Result<Vec<(KeyName, Option<SecretValue>)>> {
        read_all(self.environment_store(project, environment).as_ref(), names)
    }

    /// Stores a value in one of `project`'s profiles, which it creates when new.
    /// Without `replace`, an existing value there is an error.
    pub fn add_to_environment(
        &self,
        project: &Project,
        environment: &EnvName,
        name: &KeyName,
        value: &SecretValue,
        replace: bool,
    ) -> Result<()> {
        let store = self.environment_store(project, environment);
        if !replace && store.value(name)?.is_some() {
            return Err(KeynookError::with_hint(
                format!("{name} is already in {} {environment}.", project.name()),
                format!("Replace its value with: keynook set {name} --profile {environment}"),
            ));
        }
        store.set_value(value, name)?;
        let book = self.projects();
        let mut entry = book.load(project)?;
        if entry.environments.insert(environment.clone()) {
            book.save(project, &entry)?;
        }
        self.refresh_shells()
    }

    /// Makes an empty profile for `project`. Returns false when it has one by that name.
    pub fn create_environment(&self, project: &Project, environment: &EnvName) -> Result<bool> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        if !entry.environments.insert(environment.clone()) {
            return Ok(false);
        }
        book.save(project, &entry)?;
        self.refresh_env_files()?;
        Ok(true)
    }

    /// Renames a value in one of `project`'s profiles.
    pub fn rename_in_environment(
        &self,
        project: &Project,
        environment: &EnvName,
        old: &KeyName,
        new: &KeyName,
    ) -> Result<()> {
        let store = self.environment_store(project, environment);
        let Some(value) = store.value(old)? else {
            return Err(KeynookError::new(format!(
                "{} {environment} has no {old}.",
                project.name()
            )));
        };
        if store.value(new)?.is_some() {
            return Err(KeynookError::new(format!(
                "{new} is already in {} {environment}.",
                project.name()
            )));
        }
        store.set_value(&value, new)?;
        store.remove_value(old)?;
        self.refresh_shells()
    }

    /// Renames one of `project`'s profiles, its values with it. A project that used it
    /// uses it under the new name.
    pub fn rename_environment(
        &self,
        project: &Project,
        old: &EnvName,
        new: &EnvName,
    ) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        if !entry.environments.contains(old) {
            return Err(no_environment(project, old));
        }
        if entry.environments.contains(new) {
            return Err(KeynookError::new(format!(
                "{} already has {new}.",
                project.name()
            )));
        }
        // Copy every value before the old ones go, so a failure leaves the profile whole.
        let names = self.environment_keys(project, old)?;
        let (from, to) = (
            self.environment_store(project, old),
            self.environment_store(project, new),
        );
        for name in &names {
            if let Some(value) = from.value(name)? {
                to.set_value(&value, name)?;
            }
        }
        let was_current = entry.current_environment().as_ref() == Some(old);
        entry.environments.remove(old);
        entry.environments.insert(new.clone());
        if was_current {
            entry.current = Some(new.clone());
        }
        book.save(project, &entry)?;
        for name in &names {
            from.remove_value(name)?;
        }
        self.refresh_shells()
    }

    /// Deletes a value from a profile. Returns false when there was none.
    pub fn remove_from_environment(
        &self,
        project: &Project,
        environment: &EnvName,
        name: &KeyName,
    ) -> Result<bool> {
        let removed = self
            .environment_store(project, environment)
            .remove_value(name)?;
        self.refresh_shells()?;
        Ok(removed)
    }

    /// Deletes a profile and every value in it. Returns how many values went.
    pub fn remove_environment(&self, project: &Project, environment: &EnvName) -> Result<usize> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        if !entry.environments.contains(environment) {
            return Err(no_environment(project, environment));
        }
        let keys = self.environment_keys(project, environment)?;
        let store = self.environment_store(project, environment);
        for name in &keys {
            store.remove_value(name)?;
        }
        entry.environments.remove(environment);
        if entry.current.as_ref() == Some(environment) {
            entry.current = None;
        }
        book.save(project, &entry)?;
        self.refresh_shells()?;
        Ok(keys.len())
    }

    /// Deletes every project profile's values, those of projects since forgotten too,
    /// as uninstalling does. Returns how many went.
    pub fn remove_environment_values(&self) -> Result<usize> {
        let mut removed = 0;
        for item in self.store.stored_names()? {
            let Some((scope, name)) = item
                .strip_prefix("env.")
                .and_then(|_| item.rsplit_once('.'))
            else {
                continue;
            };
            let Ok(name) = KeyName::new(name) else {
                continue;
            };
            if self.store.within(scope).remove_value(&name)? {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Makes `profile` the one `project`'s commands and shells use.
    pub fn switch_environment(&self, project: &Project, environment: &EnvName) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        if !entry.environments.contains(environment) {
            return Err(no_environment(project, environment));
        }
        entry.current = Some(environment.clone());
        book.save(project, &entry)?;
        self.refresh_shells()
    }

    /// Whether shells inside `project` load its keys.
    /// Serves the project's profiles as .env files, or stops.
    pub fn set_env_files(&self, project: &Project, on: bool) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        entry.files = on;
        book.save(project, &entry)?;
        self.refresh_env_files()
    }

    /// Rewrites the list the .env file server reads, when a project or profile changed.
    pub fn refresh_env_files(&self) -> Result<()> {
        let projects: Vec<(std::path::PathBuf, Vec<EnvName>)> = self
            .projects()
            .all()
            .into_iter()
            .filter(|(_, entry)| entry.files)
            .filter_map(|(_, entry)| Some((entry.root?, entry.environments.into_iter().collect())))
            .collect();
        crate::env_files::write_list(&self.environment, &crate::env_files::list_text(&projects))
    }

    /// What one of the project's .env files holds: with a profile, everything a command run
    /// with it gets; without, `.env`, the keys it reads that no profile fills.
    pub fn env_file_plan(&self, project: &Project, profile: Option<&EnvName>) -> Result<Plan> {
        if profile.is_some() {
            return self.plan_in(project, profile);
        }
        let mut plan = self.plan_in(project, None)?;
        plan.needs.retain(|n| !n.in_environment);
        plan.environment = None;
        Ok(plan)
    }

    pub fn set_shell(&self, project: &Project, on: bool) -> Result<()> {
        let book = self.projects();
        let mut entry = book.load(project)?;
        entry.shell = on;
        book.save(project, &entry)?;
        self.refresh_shells()
    }

    /// Rewrites the list the shell hook reads, with a new stamp, so shells inside those
    /// projects load their keys again at the next prompt.
    pub fn refresh_shells(&self) -> Result<()> {
        self.refresh_env_files()?;
        let roots: Vec<std::path::PathBuf> = self
            .projects()
            .all()
            .into_iter()
            .filter(|(_, entry)| entry.shell)
            .filter_map(|(_, entry)| entry.root)
            .collect();
        crate::shells::write(&self.environment, &roots)
    }

    /// Asks, when needed, whether `plan`'s project may read its keys, and records a yes as a
    /// grant. `command` is shown in the prompt.
    /// A protected profile (prod) asks every time, even with approval off, and keeps
    /// no grant.
    pub fn access(&self, plan: &Plan, command: Option<&str>, now: OffsetDateTime) -> Access {
        let asking = self.settings().approval;
        self.access_when(plan, command, now, asking)
    }

    /// Like `access`, for a program reading a served .env file named `file`: it asks with
    /// approval off too, unless file approval is off as well.
    pub fn access_file(&self, plan: &Plan, file: &str, now: OffsetDateTime) -> Access {
        let settings = self.settings();
        self.access_when(
            plan,
            Some(file),
            now,
            settings.approval || settings.file_approval,
        )
    }

    fn access_when(
        &self,
        plan: &Plan,
        command: Option<&str>,
        now: OffsetDateTime,
        asking: bool,
    ) -> Access {
        if plan.environment.as_ref().is_some_and(EnvName::is_protected) {
            let keys = plan.filled().count();
            if keys == 0 {
                return Access::Granted(None);
            }
            let request = Request {
                project: plan_label(plan),
                command: command.map(str::to_owned),
                keys,
                minutes: 0,
            };
            return match self.approver.approve(&request) {
                Approval::Approved => Access::Granted(None),
                Approval::Denied => Access::Denied,
                Approval::Unavailable(reason) => Access::Unavailable(reason),
            };
        }
        if !asking {
            return Access::Granted(None);
        }
        let settings = self.settings();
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

    /// Asks for a grant of `minutes` now, whatever grant there is. With approval off it
    /// still grants, for the served .env files that ask.
    pub fn allow(&self, plan: &Plan, minutes: u32, now: OffsetDateTime) -> Access {
        let settings = self.settings();
        if !settings.approval && !settings.file_approval {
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
            project: plan_label(plan),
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

    /// The values for `plan`'s filled needs, under the names the program reads: from its
    /// profile where that holds the name, else from your own keys.
    pub fn values(&self, plan: &Plan) -> Result<Vec<(KeyName, SecretValue)>> {
        let filled: Vec<&NeedState> = plan.needs.iter().filter(|n| n.present).collect();
        let own: Vec<KeyName> = filled
            .iter()
            .filter(|n| !n.in_environment)
            .map(|n| n.need.key.clone())
            .collect();
        let here: Vec<KeyName> = filled
            .iter()
            .filter(|n| n.in_environment)
            .map(|n| n.need.name.clone())
            .collect();
        let profile = match &plan.environment {
            Some(environment) if !here.is_empty() => {
                Some(self.environment_store(&plan.project, environment))
            }
            _ => None,
        };
        // Own keys and the profile's values in one round of reads.
        let mut reads: Vec<(&dyn SecretStore, &KeyName)> =
            own.iter().map(|name| (self.store.as_ref(), name)).collect();
        if let Some(store) = &profile {
            reads.extend(here.iter().map(|name| (store.as_ref(), name)));
        }
        let read = crate::store::read_each(&reads)?;
        let (own_values, here_values) = read.split_at(own.len());
        let mut own = own_values.iter();
        let mut here = here_values.iter();
        Ok(filled
            .iter()
            .filter_map(|state| {
                let value = if state.in_environment {
                    here.next()?
                } else {
                    own.next()?
                };
                Some((state.need.name.clone(), value.clone()?))
            })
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

/// Where a profile's values live in the store: under the project and the profile,
/// so two projects' prod never meet. The project part is a short hash of its identity.
pub fn environment_scope(project: &ProjectId, environment: &EnvName) -> String {
    use sha2::{Digest, Sha256};
    let digest: String = Sha256::digest(project.as_str())
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("env.{digest}.{environment}")
}

/// The key names stored under `scope`, from a listing of the whole store.
fn names_under(listed: &[String], scope: &str) -> BTreeSet<KeyName> {
    let lead = format!("{scope}.");
    listed
        .iter()
        .filter_map(|name| name.strip_prefix(&lead))
        .filter_map(|name| KeyName::new(name).ok())
        .collect()
}

/// "shop", or "shop (prod)" with a profile, for prompts.
fn plan_label(plan: &Plan) -> String {
    match &plan.environment {
        Some(environment) => format!("{} ({environment})", plan.project.name()),
        None => plan.project.name(),
    }
}

fn no_environment(project: &Project, environment: &EnvName) -> KeynookError {
    KeynookError::with_hint(
        format!("{} has no {environment} profile.", project.name()),
        format!("Create it by adding a key to it: keynook add NAME --profile {environment}"),
    )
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

    /// Says yes, counting each time it's asked.
    struct Counting(std::sync::atomic::AtomicUsize);

    impl Approver for Counting {
        fn approve(&self, _: &Request) -> Approval {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Approval::Approved
        }
    }

    #[test]
    fn with_file_approval_a_served_file_asks_once_even_with_approval_off() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.example"),
            "OPENAI_API_KEY=
",
        )
        .unwrap();
        let counting = Arc::new(Counting(Default::default()));
        let k = Keynook {
            environment: KeynookEnvironment::new(|_| None, home.path().to_owned()),
            store: Arc::new(MemoryStore::with(&[("OPENAI_API_KEY", "sk-1234567890")])),
            approver: counting.clone(),
            store_name: "test store",
        };
        assert!(!k.settings().approval && !k.settings().file_approval);
        let asked = || counting.0.load(std::sync::atomic::Ordering::SeqCst);
        let plan = k.plan(&Project::find(&root)).unwrap();
        assert_eq!(k.access_file(&plan, ".env", now()), Access::Granted(None));
        assert_eq!(asked(), 0, "by default a served file reads without asking");
        let mut settings = k.settings();
        settings.file_approval = true;
        k.settings_file().save(&settings).unwrap();
        assert_eq!(k.access(&plan, None, now()), Access::Granted(None));
        assert_eq!(asked(), 0, "keynook run doesn't ask with approval off");
        let Access::Granted(Some(until)) = k.access_file(&plan, ".env", now()) else {
            panic!("approved, with a grant")
        };
        assert_eq!(asked(), 1, "the first read of a served file asks");
        assert_eq!(
            k.access_file(&plan, ".env.development", now()),
            Access::Granted(Some(until))
        );
        assert_eq!(asked(), 1, "the grant answers the next read");
        assert_eq!(
            k.access_file(&plan, ".env", until),
            Access::Granted(Some(until + Duration::minutes(15)))
        );
        assert_eq!(asked(), 2, "and asks again once it ends");

        settings.file_approval = false;
        k.settings_file().save(&settings).unwrap();
        k.grants().revoke(None, now()).unwrap();
        assert_eq!(k.access_file(&plan, ".env", now()), Access::Granted(None));
        assert_eq!(asked(), 2, "file approval off: no question");
    }

    #[test]
    fn allow_grants_for_served_files_that_ask_with_approval_off() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(&root).unwrap();
        let k = Keynook {
            environment: KeynookEnvironment::new(|_| None, home.path().to_owned()),
            store: Arc::new(MemoryStore::default()),
            approver: Arc::new(FixedApprover(Approval::Approved)),
            store_name: "test store",
        };
        let mut settings = k.settings();
        settings.file_approval = true;
        k.settings_file().save(&settings).unwrap();
        let project = Project::find(&root);
        let plan = k.plan(&project).unwrap();
        assert!(matches!(
            k.allow(&plan, 60, now()),
            Access::Granted(Some(_))
        ));
        assert!(k.grants().active(&project.id, now()).is_some());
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
            plan.missing()
                .map(|n| n.need.name.as_str())
                .collect::<Vec<_>>(),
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

    fn env(raw: &str) -> EnvName {
        EnvName::new(raw).unwrap()
    }

    fn secret(raw: &str) -> SecretValue {
        SecretValue::new(raw).unwrap()
    }

    #[test]
    fn served_env_files_follow_the_profiles_and_env_holds_only_your_own_keys() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.example"),
            "DATABASE_URL=\nOPENAI_API_KEY=\n",
        )
        .unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[("OPENAI_API_KEY", "sk-own-123456")]),
            Approval::Approved,
        );
        let project = Project::find(&root);
        let list = || {
            std::fs::read_to_string(crate::env_files::list_file(&k.environment)).unwrap_or_default()
        };
        k.set_env_files(&project, true).unwrap();
        assert_eq!(list(), format!("{}\t\n", project.root.display()));
        k.create_environment(&project, &env("qa")).unwrap();
        assert_eq!(
            list(),
            format!("{}\tqa\n", project.root.display()),
            "a new, empty profile"
        );
        k.add_to_environment(
            &project,
            &env("dev"),
            &name("DATABASE_URL"),
            &secret("postgres://dev"),
            false,
        )
        .unwrap();
        assert_eq!(list(), format!("{}\tdev qa\n", project.root.display()));
        k.rename_environment(&project, &env("qa"), &env("staging"))
            .unwrap();
        assert_eq!(list(), format!("{}\tdev staging\n", project.root.display()));
        let names = |plan: &Plan| -> Vec<String> {
            k.values(plan)
                .unwrap()
                .into_iter()
                .map(|(n, _)| n.to_string())
                .collect()
        };
        let env_file = k.env_file_plan(&project, None).unwrap();
        assert_eq!(env_file.environment, None);
        assert_eq!(
            names(&env_file),
            vec!["OPENAI_API_KEY"],
            ".env leaves profile values out"
        );
        let dev = k.env_file_plan(&project, Some(&env("dev"))).unwrap();
        assert_eq!(names(&dev), vec!["DATABASE_URL", "OPENAI_API_KEY"]);
        k.set_env_files(&project, false).unwrap();
        assert_eq!(list(), "", "no project serves its files");
    }

    #[test]
    fn a_name_another_profile_holds_is_missing_from_a_profile_without_it() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.example"),
            "REDIS_URL=\nPORT=\nOPENAI_API_KEY=\n",
        )
        .unwrap();
        let k = keynook(home.path(), MemoryStore::default(), Approval::Approved);
        let project = Project::find(&root);
        k.add_to_environment(
            &project,
            &env("dev"),
            &name("REDIS_URL"),
            &secret("redis://dev"),
            false,
        )
        .unwrap();
        k.create_environment(&project, &env("staging")).unwrap();
        let dev = k.plan_in(&project, Some(&env("dev"))).unwrap();
        assert_eq!(
            dev.missing()
                .map(|n| dev.add_command(n))
                .collect::<Vec<_>>(),
            vec!["keynook add OPENAI_API_KEY"]
        );
        // REDIS_URL reads like a setting, but dev holds it, so staging lacks it too; PORT
        // stays a setting.
        let staging = k.plan_in(&project, Some(&env("staging"))).unwrap();
        assert_eq!(
            staging
                .missing()
                .map(|n| staging.add_command(n))
                .collect::<Vec<_>>(),
            vec![
                "keynook add OPENAI_API_KEY",
                "keynook add REDIS_URL --profile staging"
            ]
        );
    }

    #[test]
    fn an_environment_fills_its_names_and_the_rest_come_from_your_own_keys() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(".env.example"),
            "OPENAI_API_KEY=\nDATABASE_URL=\n",
        )
        .unwrap();
        let k = keynook(
            home.path(),
            MemoryStore::with(&[
                ("OPENAI_API_KEY", "sk-own-123456"),
                ("DATABASE_URL", "own-db"),
            ]),
            Approval::Approved,
        );
        let project = Project::find(&root);
        let url = name("DATABASE_URL");
        k.add_to_environment(
            &project,
            &env("development"),
            &url,
            &secret("postgres://dev"),
            false,
        )
        .unwrap();
        k.add_to_environment(&project, &env("qa"), &url, &secret("postgres://qa"), false)
            .unwrap();
        k.add_to_environment(
            &project,
            &env("qa"),
            &name("QA_ONLY_TOKEN"),
            &secret("qa-token-1"),
            false,
        )
        .unwrap();
        let read = |plan: &Plan| -> Vec<(String, String)> {
            k.values(plan)
                .unwrap()
                .into_iter()
                .map(|(n, v)| (n.to_string(), v.exposed().to_owned()))
                .collect()
        };
        // dev is current without choosing, as .env.development was.
        let dev = k.plan(&project).unwrap();
        assert_eq!(dev.environment, Some(env("dev")));
        assert_eq!(
            read(&dev),
            vec![
                ("DATABASE_URL".into(), "postgres://dev".into()),
                ("OPENAI_API_KEY".into(), "sk-own-123456".into()),
            ]
        );
        k.switch_environment(&project, &env("qa")).unwrap();
        let qa = k.plan(&project).unwrap();
        assert_eq!(
            read(&qa),
            vec![
                ("DATABASE_URL".into(), "postgres://qa".into()),
                ("OPENAI_API_KEY".into(), "sk-own-123456".into()),
                ("QA_ONLY_TOKEN".into(), "qa-token-1".into()),
            ],
            "a name only qa holds is still passed"
        );
        assert!(
            k.plan_in(&project, Some(&env("prod"))).is_err(),
            "a profile that doesn't exist is an error, not your own keys"
        );
        let own = k.keys().unwrap();
        assert_eq!(
            own.iter().map(KeyName::as_str).collect::<Vec<_>>(),
            vec!["DATABASE_URL", "OPENAI_API_KEY"],
            "profile values never show among your own keys"
        );
        assert_eq!(k.remove_environment(&project, &env("qa")).unwrap(), 2);
        assert_eq!(k.plan(&project).unwrap().environment, Some(env("dev")));
        assert_eq!(
            k.remove_environment_values().unwrap(),
            1,
            "uninstalling leaves no profile value behind"
        );
        assert_eq!(
            k.store.stored_names().unwrap().len(),
            2,
            "your own keys are separate"
        );
    }

    #[test]
    fn two_projects_prod_never_meet() {
        let home = tempfile::tempdir().unwrap();
        let (a, b) = (home.path().join("a"), home.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let k = keynook(home.path(), MemoryStore::default(), Approval::Approved);
        let (a, b) = (Project::find(&a), Project::find(&b));
        let url = name("DATABASE_URL");
        k.add_to_environment(&a, &env("prod"), &url, &secret("postgres://a"), false)
            .unwrap();
        k.add_to_environment(&b, &env("prod"), &url, &secret("postgres://b"), false)
            .unwrap();
        assert_eq!(
            k.environment_value(&a, &env("prod"), &url)
                .unwrap()
                .unwrap()
                .exposed(),
            "postgres://a"
        );
        assert_eq!(
            k.environment_value(&b, &env("prod"), &url)
                .unwrap()
                .unwrap()
                .exposed(),
            "postgres://b"
        );
    }

    #[test]
    fn prod_asks_every_time_even_with_approval_off() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let k = keynook(home.path(), MemoryStore::default(), Approval::Approved);
        let mut settings = k.settings();
        settings.approval = false;
        k.settings_file().save(&settings).unwrap();
        let project = Project::find(&root);
        k.add_to_environment(
            &project,
            &env("prod"),
            &name("DATABASE_URL"),
            &secret("postgres://prod"),
            false,
        )
        .unwrap();
        let plan = k.plan_in(&project, Some(&env("prod"))).unwrap();
        assert_eq!(
            k.access(&plan, Some("npm start"), now()),
            Access::Granted(None)
        );
        assert!(
            k.grants().active(&project.id, now()).is_none(),
            "a yes for prod is kept for nothing"
        );
        let refusing = Keynook {
            approver: Arc::new(FixedApprover(Approval::Denied)),
            ..k
        };
        assert_eq!(refusing.access(&plan, None, now()), Access::Denied);
        let headless = Keynook {
            approver: Arc::new(FixedApprover(Approval::Unavailable("no screen".into()))),
            ..refusing
        };
        assert_eq!(
            headless.access(&plan, None, now()),
            Access::Unavailable("no screen".into()),
            "with nobody to ask, prod's keys stay in"
        );
    }

    #[test]
    fn the_shell_list_names_projects_that_load_their_keys_and_changes_stamp() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let k = keynook(home.path(), MemoryStore::default(), Approval::Approved);
        let project = Project::find(&root);
        k.set_shell(&project, true).unwrap();
        let (first, found) = crate::shells::find(&k.environment, &root.join("src")).unwrap();
        assert_eq!(found, project.root);
        k.add(&name("A_KEY"), &secret("a-value-1"), false).unwrap();
        let (second, _) = crate::shells::find(&k.environment, &root).unwrap();
        assert_ne!(first, second, "a key change makes shells load again");
        assert!(crate::shells::find(&k.environment, home.path()).is_none());
        k.set_shell(&project, false).unwrap();
        assert!(!crate::shells::any(&k.environment));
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
