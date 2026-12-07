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
