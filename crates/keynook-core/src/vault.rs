use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::apps_profile::OverrideLog;
use crate::error::{KeynookError, Result};
use crate::profile_book::{ProfileBook, ProfileStore};
use crate::project::Profile;
use crate::registry::{Entry, Registry};
use crate::{KeyName, KeyScope, SecretValue, ValueHint};

/// Where key values live: the Keychain on macOS, Credential Manager on Windows, the Secret
/// Service on Linux.
pub trait SecretStore: Send + Sync {
    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>>;
    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()>;
    /// Returns false when there was nothing to remove.
    fn remove_value(&self, name: &KeyName) -> Result<bool>;
    /// Every name this store holds a value for, including ones no registry lists.
    fn stored_names(&self) -> Result<Vec<String>>;
}

/// The environment that apps started from now on inherit: launchd's on macOS, the systemd
/// user manager's on Linux. Windows has none that isn't written to disk, so apps there don't
/// get keys.
pub trait SessionEnvironment: Send + Sync {
    fn value(&self, name: &KeyName) -> Result<Option<String>>;
    fn set(&self, value: &SecretValue, name: &KeyName) -> Result<()>;
    fn unset(&self, name: &KeyName) -> Result<()>;
}

/// What a change did to the session after the store was updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publication {
    /// The session now matches: it holds the value, or no longer holds a removed key.
    Published,
    /// The key's scope keeps it out of apps, and the session doesn't hold it.
    KeptOutOfApps,
    /// This system gives apps no keys, so there was nothing to change.
    NoApps,
    Failed(KeynookError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub had_value: bool,
    pub session: Publication,
}

/// One key's value as read from the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupResult {
    Found(SecretValue),
    Missing,
    Failed(KeynookError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    pub name: KeyName,
    pub result: LookupResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Published,
    /// The key's scope keeps it out of apps; it was taken out of the session.
    KeptOutOfApps,
    NoApps,
    Missing,
    Failed(KeynookError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishResult {
    pub name: KeyName,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    /// The session holds the stored value.
    Current,
    /// The session holds a different value, or a value for a key with nothing stored.
    Stale,
    Absent,
    /// This system gives apps no keys.
    Unavailable,
    Unknown(KeynookError),
}

/// What the store holds for the key, as a hint: never the value itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    Found(ValueHint),
    Missing,
    Failed(KeynookError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStatus {
    pub name: KeyName,
    pub scope: KeyScope,
    pub stored: Stored,
    pub session: SessionState,
}

impl KeyStatus {
    /// Whether the session differs from what the scope asks for, so `keynook publish` would
    /// change it.
    pub fn needs_publish(&self) -> bool {
        match (&self.session, self.scope.reaches_apps()) {
            (SessionState::Unavailable, _) => false,
            (SessionState::Current, true) => false,
            (SessionState::Absent, true) => matches!(self.stored, Stored::Found(_)),
            (_, true) => true,
            (SessionState::Absent, false) => false,
            (_, false) => true,
        }
    }
}

type ProfileSource = Arc<dyn Fn() -> Option<Profile> + Send + Sync>;

/// Keynook's rules for keys, in one place: a key is registered with a scope, has a value in the
/// store, and is in the session exactly when its scope reaches apps. Commands go through here
/// so those three stay in step.
#[derive(Clone)]
pub struct Vault {
    pub registry: Registry,
    pub store: Arc<dyn SecretStore>,
    /// None where apps get no keys (Windows).
    pub session: Option<Arc<dyn SessionEnvironment>>,
    /// The profile on everywhere, read each time so a change in Settings counts at once.
    pub profile: ProfileSource,
    /// Where the names a profile gave apps are remembered; none keeps no record.
    pub override_log: Option<OverrideLog>,
    /// The profiles the person keeps and the keys in each, next to the registry.
    pub profiles: ProfileStore,
}

impl Vault {
    pub fn new(
        registry: Registry,
        store: Arc<dyn SecretStore>,
        session: Option<Arc<dyn SessionEnvironment>>,
    ) -> Self {
        let directory = registry
            .file
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_owned();
        Self {
            registry,
            store,
            session,
            profile: Arc::new(|| None),
            override_log: None,
            profiles: ProfileStore::new(&directory),
        }
    }

    /// The profiles and the keys in each. Before the first change, keys that already filled a
    /// name by their suffix count as in it; the next change saves that, once.
    pub fn profile_book(&self) -> Result<ProfileBook> {
        let extra: Vec<Profile> = (self.profile)().into_iter().collect();
        self.profiles.load(|| self.names(), &extra)
    }

    /// Changes the profiles, then gives apps the values the profile on now picks.
    pub fn change_profiles<T>(
        &self,
        change: impl FnOnce(&mut ProfileBook) -> Result<T>,
    ) -> Result<T> {
        let extra: Vec<Profile> = (self.profile)().into_iter().collect();
        let output = self.profiles.update(|| self.names(), &extra, change)?;
        self.republish_profile();
        Ok(output)
    }

    /// Changes the profiles without publishing, for a change that publishes anyway.
    fn edit_profiles(&self, change: impl FnOnce(&mut ProfileBook) -> Result<()>) -> Result<()> {
        let extra: Vec<Profile> = (self.profile)().into_iter().collect();
        self.profiles.update(|| self.names(), &extra, change)
    }

    /// Saves the starting profiles before a key arrives, so a new key never joins one by its
    /// name.
    fn keep_profiles(&self) -> Result<()> {
        if self.profiles.file.exists() {
            return Ok(());
        }
        let extra: Vec<Profile> = (self.profile)().into_iter().collect();
        self.profiles.update(|| self.names(), &extra, |_| Ok(()))
    }

    /// Makes a profile with no keys in it yet.
    pub fn create_profile(&self, profile: &Profile) -> Result<()> {
        self.change_profiles(|book| book.create(profile))
    }

    /// Renames a profile, keeping its keys in it. A key named the old way, NAME_OLD, becomes
    /// NAME_NEW when that name is free. Returns the keys it renamed.
    pub fn rename_profile(&self, old: &Profile, new: &Profile) -> Result<Vec<(KeyName, KeyName)>> {
        let members = self.change_profiles(|book| {
            book.rename(old, new)?;
            Ok(book.members_of(new).cloned().collect::<Vec<_>>())
        })?;
        let registered = self.names()?;
        let mut renamed = Vec::new();
        for member in members {
            let (Some(was), Some(now)) = (old.variant(&member.fills), new.variant(&member.fills))
            else {
                continue;
            };
            if member.key == was && !registered.contains(&now) && self.rename(&was, &now).is_ok() {
                renamed.push((was, now));
            }
        }
        Ok(renamed)
    }

    /// Deletes a profile. Its keys stay, as keys of their own; returns them.
    pub fn delete_profile(&self, profile: &Profile) -> Result<Vec<KeyName>> {
        self.change_profiles(|book| book.delete(profile))
    }

    /// Makes a stored key `profile`'s value of `fills`.
    pub fn put_in_profile(&self, key: &KeyName, fills: &KeyName, profile: &Profile) -> Result<()> {
        self.require_registered(key)?;
        self.change_profiles(|book| book.put(key, fills, profile))
    }

    /// Takes a key out of its profile; it stays, as a key of its own. Returns whether it was in
    /// one.
    pub fn take_from_profile(&self, key: &KeyName) -> Result<bool> {
        self.change_profiles(|book| Ok(book.take(key)))
    }

    /// Stores a new key as `profile`'s value of `fills`, as FILLS_PROFILE, making the profile
    /// when there's none of that name. Returns the key's name.
    pub fn add_to_profile(
        &self,
        fills: &KeyName,
        profile: &Profile,
        value: &SecretValue,
        scope: KeyScope,
    ) -> Result<(KeyName, Publication)> {
        let key = profile.variant(fills).ok_or_else(|| {
            KeynookError::new(format!(
                "{fills}{} isn't a name Keynook can store.",
                profile.suffix()
            ))
        })?;
        if let Some(other) = self.profile_book()?.key_for(fills, profile) {
            return Err(KeynookError::with_hint(
                format!("{other} already fills {fills} in {profile}."),
                format!("Change its value with: keynook set {other}"),
            ));
        }
        let publication = self.add(&key, value, scope)?;
        self.change_profiles(|book| {
            if !book.has(profile) {
                book.create(profile)?;
            }
            book.put(&key, fills, profile)
        })?;
        Ok((key, publication))
    }

    pub fn with_profile(
        mut self,
        profile: impl Fn() -> Option<Profile> + Send + Sync + 'static,
    ) -> Self {
        self.profile = Arc::new(profile);
        self
    }

    pub fn with_override_log(mut self, log: OverrideLog) -> Self {
        self.override_log = Some(log);
        self
    }

    /// Whether apps on this system get keys at all.
    pub fn gives_apps_keys(&self) -> bool {
        self.session.is_some()
    }

    /// The names apps get from the profile's keys, each with the key that fills it: every key
    /// in the profile fills its name, unless that name is a key of its own kept out of apps.
    pub fn app_overrides(&self, entries: &[Entry]) -> HashMap<KeyName, KeyName> {
        let Some(profile) = (self.profile)() else {
            return HashMap::new();
        };
        let Ok(book) = self.profile_book() else {
            return HashMap::new();
        };
        let scopes: HashMap<&KeyName, KeyScope> =
            entries.iter().map(|e| (&e.name, e.scope)).collect();
        let mut overrides = HashMap::new();
        for member in book.members_of(&profile) {
            if !scopes.contains_key(&member.key)
                || scopes
                    .get(&member.fills)
                    .is_some_and(|scope| !scope.reaches_apps())
            {
                continue;
            }
            overrides.insert(member.fills.clone(), member.key.clone());
        }
        overrides
    }

    /// After a change, puts the profile's values back over the plain ones in the session.
    fn republish_profile(&self) {
        if (self.profile)().is_some() {
            let _ = self.publish_all();
        }
    }

    pub fn entries(&self) -> Result<Vec<Entry>> {
        Ok(self.registry.load()?.entries)
    }

    pub fn names(&self) -> Result<Vec<KeyName>> {
        Ok(self.entries()?.into_iter().map(|e| e.name).collect())
    }

    /// The keys every shell gets: those whose scope reaches shells.
    pub fn shell_names(&self) -> Result<Vec<KeyName>> {
        Ok(self
            .entries()?
            .into_iter()
            .filter(|e| e.scope.reaches_shells())
            .map(|e| e.name)
            .collect())
    }

    pub fn is_registered(&self, name: &KeyName) -> Result<bool> {
        Ok(self.names()?.contains(name))
    }

    pub fn require_registered(&self, name: &KeyName) -> Result<()> {
        if self.is_registered(name)? {
            return Ok(());
        }
        Err(KeynookError::with_hint(
            format!("{name} isn't in Keynook."),
            format!("Add it with: keynook add {name}"),
        ))
    }

    pub fn require_unregistered(&self, name: &KeyName) -> Result<()> {
        if !self.is_registered(name)? {
            return Ok(());
        }
        Err(KeynookError::with_hint(
            format!("{name} is already in Keynook."),
            format!("Change its value with: keynook set {name}"),
        ))
    }

    /// A registered key's scope.
    pub fn scope(&self, name: &KeyName) -> Result<KeyScope> {
        self.entries()?
            .into_iter()
            .find(|e| &e.name == name)
            .map(|e| e.scope)
            .ok_or_else(|| {
                KeynookError::with_hint(
                    format!("{name} isn't in Keynook."),
                    format!("Add it with: keynook add {name}"),
                )
            })
    }

    /// Stores a new key, registers it and, when its scope reaches apps, publishes it.
    pub fn add(&self, name: &KeyName, value: &SecretValue, scope: KeyScope) -> Result<Publication> {
        self.require_unregistered(name)?;
        self.keep_profiles()?;
        self.store.set_value(value, name)?;
        self.registry.update(|entries| {
            if !entries.iter().any(|e| &e.name == name) {
                entries.push(Entry::new(name.clone(), scope));
            }
            Ok(())
        })?;
        let publication = self.reconcile(name, value, scope);
        self.republish_profile();
        Ok(publication)
    }

    /// Replaces a registered key's value and updates the session to match.
    pub fn update(&self, name: &KeyName, value: &SecretValue) -> Result<Publication> {
        let scope = self.scope(name)?;
        self.store.set_value(value, name)?;
        let publication = self.reconcile(name, value, scope);
        self.republish_profile();
        Ok(publication)
    }

    /// Changes where a key goes, publishing or withdrawing it from the session to match.
    pub fn set_scope(&self, scope: KeyScope, name: &KeyName) -> Result<Publication> {
        let value = self.value(name)?;
        self.registry.update(|entries| {
            if let Some(entry) = entries.iter_mut().find(|e| &e.name == name) {
                entry.scope = scope;
            }
            Ok(())
        })?;
        let publication = self.reconcile(name, &value, scope);
        self.republish_profile();
        Ok(publication)
    }

    /// Deletes the value first, so a failure leaves the key registered and visible to
    /// `doctor` rather than a value nobody tracks.
    pub fn remove(&self, name: &KeyName) -> Result<Removal> {
        self.require_registered(name)?;
        let had_value = self.store.remove_value(name)?;
        self.registry.update(|entries| {
            entries.retain(|e| &e.name != name);
            Ok(())
        })?;
        self.edit_profiles(|book| {
            book.take(name);
            Ok(())
        })?;
        let session = self.withdraw(name);
        self.republish_profile();
        Ok(Removal { had_value, session })
    }

    /// Moves a key's value to a new name, keeping its scope and its place in the list.
    pub fn rename(&self, old: &KeyName, new: &KeyName) -> Result<Publication> {
        let value = self.value(old)?;
        let scope = self.scope(old)?;
        self.require_unregistered(new)?;
        self.keep_profiles()?;
        self.store.set_value(&value, new)?;
        self.registry.update(|entries| {
            if let Some(entry) = entries.iter_mut().find(|e| &e.name == old) {
                entry.name = new.clone();
            } else if !entries.iter().any(|e| &e.name == new) {
                entries.push(Entry::new(new.clone(), scope));
            }
            Ok(())
        })?;
        self.store.remove_value(old)?;
        self.edit_profiles(|book| {
            book.renamed_key(old, new);
            Ok(())
        })?;
        let publication = match self.withdraw(old) {
            Publication::Failed(error) => Publication::Failed(error),
            _ => self.reconcile(new, &value, scope),
        };
        self.republish_profile();
        Ok(publication)
    }

    /// A registered key's value; a missing value or an unregistered name is an error.
    pub fn value(&self, name: &KeyName) -> Result<SecretValue> {
        self.require_registered(name)?;
        self.store.value(name)?.ok_or_else(|| {
            KeynookError::with_hint(
                format!("{name} is in Keynook but has no value in the secret store."),
                format!("Set it again with: keynook set {name}"),
            )
        })
    }

    /// Reads several values at once, keeping the order of `names`.
    pub fn look_up(&self, names: &[KeyName]) -> Vec<Lookup> {
        concurrent_map(names, |name| {
            let result = match self.store.value(name) {
                Ok(Some(value)) => LookupResult::Found(value),
                Ok(None) => LookupResult::Missing,
                Err(error) => LookupResult::Failed(error),
            };
            Lookup {
                name: name.clone(),
                result,
            }
        })
    }

    /// Makes the session match the registry: every key whose scope reaches apps is published,
    /// and every other key is taken out of it. With a profile on, a name its keys fill gets the
    /// profile's value instead, and a name only a profile filled goes when the profile does.
    pub fn publish_all(&self) -> Result<Vec<PublishResult>> {
        let entries = self.entries()?;
        if !self.gives_apps_keys() {
            return Ok(entries
                .iter()
                .map(|e| PublishResult {
                    name: e.name.clone(),
                    outcome: Outcome::NoApps,
                })
                .collect());
        }
        let overrides = self.app_overrides(&entries);
        let mut results: HashMap<KeyName, Outcome> = HashMap::new();
        let mut bases: Vec<KeyName> = overrides.keys().cloned().collect();
        bases.sort();
        let filling: Vec<KeyName> = bases.iter().map(|b| overrides[b].clone()).collect();
        for (base, lookup) in bases.iter().zip(self.look_up(&filling)) {
            results.insert(base.clone(), self.publish_outcome(base, lookup.result));
        }
        let registered_for_apps: HashSet<&KeyName> = entries
            .iter()
            .filter(|e| e.scope.reaches_apps())
            .map(|e| &e.name)
            .collect();
        if let Some(log) = &self.override_log {
            for old in log.load() {
                if !overrides.contains_key(&old) && !registered_for_apps.contains(&old) {
                    let _ = self.withdraw(&old);
                }
            }
            let _ = log.save(&bases);
        }
        let for_apps: Vec<KeyName> = entries
            .iter()
            .filter(|e| e.scope.reaches_apps() && !overrides.contains_key(&e.name))
            .map(|e| e.name.clone())
            .collect();
        for lookup in self.look_up(&for_apps) {
            let outcome = self.publish_outcome(&lookup.name, lookup.result);
            results.insert(lookup.name, outcome);
        }
        for entry in entries.iter().filter(|e| !e.scope.reaches_apps()) {
            let outcome = match self.withdraw(&entry.name) {
                Publication::Failed(error) => Outcome::Failed(error),
                _ => Outcome::KeptOutOfApps,
            };
            results.insert(entry.name.clone(), outcome);
        }
        let unregistered = bases
            .iter()
            .filter(|base| !entries.iter().any(|e| &e.name == *base));
        Ok(entries
            .iter()
            .map(|e| &e.name)
            .chain(unregistered)
            .filter_map(|name| {
                results.remove(name).map(|outcome| PublishResult {
                    name: name.clone(),
                    outcome,
                })
            })
            .collect())
    }

    fn publish_outcome(&self, name: &KeyName, result: LookupResult) -> Outcome {
        match result {
            LookupResult::Found(value) => {
                match self.reconcile(name, &value, KeyScope::Everywhere) {
                    Publication::Failed(error) => Outcome::Failed(error),
                    _ => Outcome::Published,
                }
            }
            LookupResult::Missing => Outcome::Missing,
            LookupResult::Failed(error) => Outcome::Failed(error),
        }
    }

    /// Every registered key's value and session state, in registry order.
    pub fn status(&self) -> Result<Vec<KeyStatus>> {
        let entries = self.entries()?;
        Ok(self.status_of(&entries))
    }

    /// Whether each key has a value, and whether the session holds what its scope says it should.
    pub fn status_of(&self, entries: &[Entry]) -> Vec<KeyStatus> {
        let names: Vec<KeyName> = entries.iter().map(|e| e.name.clone()).collect();
        let lookups = self.look_up(&names);
        let overrides = self.app_overrides(&self.entries().unwrap_or_else(|_| entries.to_vec()));
        let filling: Vec<KeyName> = overrides.values().cloned().collect();
        let profile_values: HashMap<KeyName, LookupResult> = self
            .look_up(&filling)
            .into_iter()
            .map(|l| (l.name, l.result))
            .collect();
        let pairs: Vec<(&Entry, Lookup)> = entries.iter().zip(lookups).collect();
        concurrent_map(&pairs, |(entry, lookup)| {
            // Only a hint of the value leaves this function.
            let stored = match &lookup.result {
                LookupResult::Found(value) => Stored::Found(ValueHint::of(value)),
                LookupResult::Missing => Stored::Missing,
                LookupResult::Failed(error) => Stored::Failed(error.clone()),
            };
            let Some(session) = &self.session else {
                return KeyStatus {
                    name: entry.name.clone(),
                    scope: entry.scope,
                    stored,
                    session: SessionState::Unavailable,
                };
            };
            let published = match session.value(&entry.name) {
                Ok(published) => published,
                Err(error) => {
                    return KeyStatus {
                        name: entry.name.clone(),
                        scope: entry.scope,
                        stored,
                        session: SessionState::Unknown(error),
                    };
                }
            };
            let expected = overrides
                .get(&entry.name)
                .and_then(|key| profile_values.get(key))
                .unwrap_or(&lookup.result);
            let state = match (expected, published) {
                (_, None) => SessionState::Absent,
                (LookupResult::Found(value), Some(published)) if published == value.exposed() => {
                    SessionState::Current
                }
                _ => SessionState::Stale,
            };
            KeyStatus {
                name: entry.name.clone(),
                scope: entry.scope,
                stored,
                session: state,
            }
        })
    }

    /// Puts the value in the session when the scope reaches apps, and takes it out otherwise.
    fn reconcile(&self, name: &KeyName, value: &SecretValue, scope: KeyScope) -> Publication {
        let Some(session) = &self.session else {
            return Publication::NoApps;
        };
        if !scope.reaches_apps() {
            return match self.withdraw(name) {
                Publication::Failed(error) => Publication::Failed(error),
                _ => Publication::KeptOutOfApps,
            };
        }
        match session.set(value, name) {
            Ok(()) => Publication::Published,
            Err(error) => Publication::Failed(error),
        }
    }

    fn withdraw(&self, name: &KeyName) -> Publication {
        let Some(session) = &self.session else {
            return Publication::NoApps;
        };
        match session.unset(name) {
            Ok(()) => Publication::Published,
            Err(error) => Publication::Failed(error),
        }
    }
}

/// Maps `items` on several threads at once and keeps their order. Reading many stored items
/// can cost a process each, as on macOS.
pub fn concurrent_map<T: Sync, U: Send>(items: &[T], transform: impl Fn(&T) -> U + Sync) -> Vec<U> {
    if items.len() <= 1 {
        return items.iter().map(&transform).collect();
    }
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(items.len())
        .min(8);
    let chunk = items.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().map(&transform).collect::<Vec<U>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a lookup thread panicked"))
            .collect()
    })
}
