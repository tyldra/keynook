//! Where values live: the system's secret store, behind one trait so the rules run in tests
//! without touching the system.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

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
}

/// How many reads run at once. macOS reads through one `security` process per key, so a few
/// at a time cut the wait without starting a crowd of processes.
const PARALLEL_READS: usize = 8;

/// The values of `names`, in order, read a few at a time. The first error wins.
pub fn read_all(
    store: &dyn SecretStore,
    names: &[KeyName],
) -> Result<Vec<(KeyName, Option<SecretValue>)>> {
    let mut values = Vec::with_capacity(names.len());
    for chunk in names.chunks(PARALLEL_READS) {
        let read: Vec<Result<Option<SecretValue>>> = std::thread::scope(|scope| {
            let reads: Vec<_> = chunk
                .iter()
                .map(|name| scope.spawn(move || store.value(name)))
                .collect();
            reads
                .into_iter()
                .map(|read| {
                    read.join()
                        .unwrap_or_else(|_| Err(KeynookError::new("A read from the store failed.")))
                })
                .collect()
        });
        for (name, value) in chunk.iter().zip(read) {
            values.push((name.clone(), value?));
        }
    }
    Ok(values)
}

/// A store kept in memory, for tests. Names in `unreadable` fail to read, as a locked
/// keyring does.
#[derive(Default)]
pub struct MemoryStore {
    pub items: Mutex<HashMap<String, SecretValue>>,
    pub unreadable: Mutex<HashSet<String>>,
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

impl SecretStore for MemoryStore {
    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        if self
            .unreadable
            .lock()
            .expect("lock")
            .contains(name.as_str())
        {
            return Err(KeynookError::new("locked"));
        }
        Ok(self.items.lock().expect("lock").get(name.as_str()).cloned())
    }

    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        self.items
            .lock()
            .expect("lock")
            .insert(name.as_str().to_owned(), value.clone());
        Ok(())
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        Ok(self
            .items
            .lock()
            .expect("lock")
            .remove(name.as_str())
            .is_some())
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        Ok(self.items.lock().expect("lock").keys().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
