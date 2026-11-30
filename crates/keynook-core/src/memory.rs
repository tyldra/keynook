//! A store and a session kept in memory, for tests of Keynook and of the screen.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::error::{KeynookError, Result};
use crate::vault::{SecretStore, SessionEnvironment};
use crate::{KeyName, SecretValue};

/// A store kept in memory, with names that fail to read on demand.
#[derive(Default)]
pub struct MemoryStore {
    pub items: Mutex<HashMap<String, SecretValue>>,
    pub unreadable: Mutex<HashSet<String>>,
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

/// A session kept in memory.
#[derive(Default)]
pub struct MemorySession {
    pub values: Mutex<HashMap<String, String>>,
}

impl SessionEnvironment for MemorySession {
    fn value(&self, name: &KeyName) -> Result<Option<String>> {
        Ok(self
            .values
            .lock()
            .expect("lock")
            .get(name.as_str())
            .cloned())
    }

    fn set(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        self.values
            .lock()
            .expect("lock")
            .insert(name.as_str().to_owned(), value.exposed().to_owned());
        Ok(())
    }

    fn unset(&self, name: &KeyName) -> Result<()> {
        self.values.lock().expect("lock").remove(name.as_str());
        Ok(())
    }
}
