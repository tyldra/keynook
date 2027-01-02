//! Where values live: the system's secret store, behind one trait so the rules run in tests
//! without touching the system.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{KeynookError, Result};
use crate::{KeyName, SecretValue};

/// The system's secret store: the login Keychain, the Secret Service or Credential Manager.
/// Each key is one item named `<prefix>.<NAME>`.
pub trait SecretStore: Send + Sync {
    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>>;
    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()>;
    /// Returns false when there was nothing to remove.
    fn remove_value(&self, name: &KeyName) -> Result<bool>;
    /// The names of every item under this prefix, valid key names or not.
    fn stored_names(&self) -> Result<Vec<String>>;
    /// The same store for items named `<prefix>.<scope>.<NAME>`: a project environment's
    /// keys. A plain listing still includes them, but their names aren't key names, so they
    /// never show up among your own keys.
    fn within(&self, scope: &str) -> Box<dyn SecretStore>;
}

/// How many reads run at once. macOS reads through one `security` process per key, so a few
/// at a time cut the wait without starting a crowd of processes.
const PARALLEL_READS: usize = 8;

/// The values of `names`, in order, read a few at a time. The first error wins.
pub fn read_all(
    store: &dyn SecretStore,
    names: &[KeyName],
) -> Result<Vec<(KeyName, Option<SecretValue>)>> {
    let reads: Vec<(&dyn SecretStore, &KeyName)> = names.iter().map(|name| (store, name)).collect();
    Ok(names.iter().cloned().zip(read_each(&reads)?).collect())
}

/// The value of each name in its store, in order, read a few at a time across stores, so a
/// project's own keys and its profile's values come in one round. The first error wins.
pub fn read_each(reads: &[(&dyn SecretStore, &KeyName)]) -> Result<Vec<Option<SecretValue>>> {
    let mut values = Vec::with_capacity(reads.len());
    for chunk in reads.chunks(PARALLEL_READS) {
        let read: Vec<Result<Option<SecretValue>>> = std::thread::scope(|scope| {
            let reads: Vec<_> = chunk
                .iter()
                .map(|&(store, name)| scope.spawn(move || store.value(name)))
                .collect();
            reads
                .into_iter()
                .map(|read| {
                    read.join()
                        .unwrap_or_else(|_| Err(KeynookError::new("A read from the store failed.")))
                })
                .collect()
        });
        for value in read {
            values.push(value?);
        }
    }
    Ok(values)
}

/// A listing, and when it was made.
type Listing = Arc<Mutex<Option<(Instant, Vec<String>)>>>;

/// How long a listing is reused.
const LISTING_LASTS: Duration = Duration::from_secs(2);

/// A store that keeps its listing for a moment. Listing the macOS Keychain dumps every item
/// in it, and one command can list several times (once per profile, say). Any write through
/// it, or through a store made by its `within`, forgets the listing at once; a change made
/// elsewhere shows within two seconds.
pub struct CachedListing {
    inner: Arc<dyn SecretStore>,
    listing: Listing,
    /// Whether this is the store itself, whose listing is kept, or one made by `within`.
    root: bool,
}

impl CachedListing {
    pub fn new(inner: Arc<dyn SecretStore>) -> Self {
        Self {
            inner,
            listing: Arc::new(Mutex::new(None)),
            root: true,
        }
    }

    /// Called after each write: a listing another thread makes during one may be from before it.
    fn forget(&self) {
        *self.listing.lock().expect("lock") = None;
    }
}

impl SecretStore for CachedListing {
    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        self.inner.value(name)
    }

    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        let written = self.inner.set_value(value, name);
        self.forget();
        written
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        let removed = self.inner.remove_value(name);
        self.forget();
        removed
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        if !self.root {
            return self.inner.stored_names();
        }
        if let Some((at, names)) = self.listing.lock().expect("lock").as_ref()
            && at.elapsed() < LISTING_LASTS
        {
            return Ok(names.clone());
        }
        let names = self.inner.stored_names()?;
        *self.listing.lock().expect("lock") = Some((Instant::now(), names.clone()));
        Ok(names)
    }

    fn within(&self, scope: &str) -> Box<dyn SecretStore> {
        Box::new(Self {
            inner: Arc::from(self.inner.within(scope)),
            listing: Arc::clone(&self.listing),
            root: false,
        })
    }
}

/// A store kept in memory, for tests. Names in `unreadable` fail to read, as a locked
/// keyring does.
#[derive(Default)]
pub struct MemoryStore {
    pub items: Arc<Mutex<HashMap<String, SecretValue>>>,
    pub unreadable: Arc<Mutex<HashSet<String>>>,
    /// "" for the store itself, "<scope>." for one made by `within`.
    scope: String,
}

impl MemoryStore {
    /// A store holding `pairs`.
    pub fn with(pairs: &[(&str, &str)]) -> Self {
        let store = Self::default();
        for (name, value) in pairs {
            store.items.lock().expect("lock").insert(
                (*name).to_owned(),
                SecretValue::new(*value).expect("a valid test value"),
            );
        }
        store
    }
}

impl MemoryStore {
    fn item(&self, name: &KeyName) -> String {
        format!("{}{name}", self.scope)
    }
}

impl SecretStore for MemoryStore {
    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        let item = self.item(name);
        if self.unreadable.lock().expect("lock").contains(&item) {
            return Err(KeynookError::new("locked"));
        }
        Ok(self.items.lock().expect("lock").get(&item).cloned())
    }

    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        self.items
            .lock()
            .expect("lock")
            .insert(self.item(name), value.clone());
        Ok(())
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        Ok(self
            .items
            .lock()
            .expect("lock")
            .remove(&self.item(name))
            .is_some())
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        Ok(self
            .items
            .lock()
            .expect("lock")
            .keys()
            .filter_map(|item| item.strip_prefix(&self.scope))
            .map(str::to_owned)
            .collect())
    }

    fn within(&self, scope: &str) -> Box<dyn SecretStore> {
        Box::new(Self {
            items: Arc::clone(&self.items),
            unreadable: Arc::clone(&self.unreadable),
            scope: format!("{}{scope}.", self.scope),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{OnceLock, Weak};

    use super::*;

    /// Counts listings, to see which reach the store.
    struct Counting(MemoryStore, Arc<Mutex<usize>>);

    impl SecretStore for Counting {
        fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
            self.0.value(name)
        }
        fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
            self.0.set_value(value, name)
        }
        fn remove_value(&self, name: &KeyName) -> Result<bool> {
            self.0.remove_value(name)
        }
        fn stored_names(&self) -> Result<Vec<String>> {
            *self.1.lock().unwrap() += 1;
            self.0.stored_names()
        }
        fn within(&self, scope: &str) -> Box<dyn SecretStore> {
            Box::new(Counting(
                MemoryStore {
                    items: Arc::clone(&self.0.items),
                    unreadable: Arc::clone(&self.0.unreadable),
                    scope: format!("{}{scope}.", self.0.scope),
                },
                Arc::clone(&self.1),
            ))
        }
    }

    #[test]
    fn a_listing_is_reused_until_anything_is_written() {
        let listings = Arc::new(Mutex::new(0));
        let store = CachedListing::new(Arc::new(Counting(
            MemoryStore::with(&[("A_KEY", "one-value")]),
            Arc::clone(&listings),
        )));
        let value = SecretValue::new("two-value").unwrap();
        assert_eq!(store.stored_names().unwrap(), vec!["A_KEY"]);
        assert_eq!(store.stored_names().unwrap(), vec!["A_KEY"]);
        assert_eq!(*listings.lock().unwrap(), 1, "the second listing is kept");
        store.set_value(&value, &names(&["B_KEY"])[0]).unwrap();
        let mut listed = store.stored_names().unwrap();
        listed.sort();
        assert_eq!(listed, vec!["A_KEY", "B_KEY"], "a write is seen at once");
        store
            .within("env.shop.qa")
            .set_value(&value, &names(&["C_KEY"])[0])
            .unwrap();
        assert!(
            store
                .stored_names()
                .unwrap()
                .contains(&"env.shop.qa.C_KEY".to_owned()),
            "so is a write to a profile"
        );
        assert_eq!(*listings.lock().unwrap(), 3);
    }

    /// Lists through the cache while a write is under way, as another thread can.
    struct ListsDuringWrites(MemoryStore, Arc<OnceLock<Weak<CachedListing>>>);

    impl SecretStore for ListsDuringWrites {
        fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
            self.0.value(name)
        }
        fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
            let cache = self.1.get().and_then(Weak::upgrade).unwrap();
            cache.stored_names()?;
            self.0.set_value(value, name)
        }
        fn remove_value(&self, name: &KeyName) -> Result<bool> {
            self.0.remove_value(name)
        }
        fn stored_names(&self) -> Result<Vec<String>> {
            self.0.stored_names()
        }
        fn within(&self, scope: &str) -> Box<dyn SecretStore> {
            self.0.within(scope)
        }
    }

    #[test]
    fn a_listing_made_during_a_write_is_forgotten() {
        let cache = Arc::new(OnceLock::new());
        let store = Arc::new(CachedListing::new(Arc::new(ListsDuringWrites(
            MemoryStore::default(),
            Arc::clone(&cache),
        ))));
        cache.set(Arc::downgrade(&store)).unwrap();
        let value = SecretValue::new("a-value").unwrap();
        store.set_value(&value, &names(&["A_KEY"])[0]).unwrap();
        assert_eq!(store.stored_names().unwrap(), vec!["A_KEY"]);
    }

    #[test]
    fn reads_across_stores_come_back_in_order() {
        let store = MemoryStore::with(&[("A_KEY", "own-value"), ("env.qa.A_KEY", "qa-value")]);
        let qa = store.within("env.qa");
        let a = &names(&["A_KEY"])[0];
        let read = read_each(&[
            (&store, a),
            (qa.as_ref(), a),
            (&store, &names(&["NONE"])[0]),
        ])
        .unwrap();
        let read: Vec<Option<&str>> = read
            .iter()
            .map(|v| v.as_ref().map(|v| v.exposed()))
            .collect();
        assert_eq!(read, vec![Some("own-value"), Some("qa-value"), None]);
    }

    fn names(raw: &[&str]) -> Vec<KeyName> {
        raw.iter().map(|name| KeyName::new(name).unwrap()).collect()
    }

    #[test]
    fn reads_many_keys_in_order_across_batches() {
        let pairs: Vec<(String, String)> = (0..20)
            .map(|i| (format!("KEY_{i:02}"), format!("value-{i:02}")))
            .collect();
        let borrowed: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let store = MemoryStore::with(&borrowed);
        let mut wanted: Vec<KeyName> = pairs
            .iter()
            .rev()
            .map(|(name, _)| KeyName::new(name).unwrap())
            .collect();
        wanted.push(KeyName::new("MISSING").unwrap());
        let read = read_all(&store, &wanted).unwrap();
        assert_eq!(read.len(), 21);
        for ((name, value), wanted) in read.iter().zip(&wanted) {
            assert_eq!(name, wanted);
            if name.as_str() == "MISSING" {
                assert!(value.is_none());
            } else {
                let expected = name.as_str().replace("KEY_", "value-");
                assert_eq!(value.as_ref().unwrap().exposed(), expected);
            }
        }
    }

    #[test]
    fn a_failed_read_fails_the_whole_read() {
        let store = MemoryStore::with(&[("A_KEY", "a-value"), ("B_KEY", "b-value")]);
        store.unreadable.lock().unwrap().insert("B_KEY".into());
        assert!(read_all(&store, &names(&["A_KEY", "B_KEY"])).is_err());
    }
}
