//! Windows: Credential Manager for values, and Windows Hello (face, fingerprint or PIN) for
//! approval.

use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error as KeyringError};
use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::core::HSTRING;

use super::Platform;
use crate::approval::{Approval, Approver, Request};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::store::SecretStore;
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    Platform {
        store: Arc::new(CredentialManagerStore::new(&environment.service_prefix)),
        approver: Arc::new(WindowsHello),
        store_name: "Credential Manager",
    }
}

/// Keeps values as generic credentials named `<prefix>.<NAME>`, stored on this computer only.
pub struct CredentialManagerStore {
    pub service_prefix: String,
    store: std::sync::OnceLock<std::result::Result<Arc<CredentialStore>, String>>,
}

impl CredentialManagerStore {
    pub fn new(service_prefix: &str) -> Self {
        Self {
            service_prefix: service_prefix.into(),
            store: Default::default(),
        }
    }

    fn store(&self) -> Result<&Arc<CredentialStore>> {
        let store = self.store.get_or_init(|| {
            windows_native_keyring_store::Store::new()
                .map(|store| store as Arc<CredentialStore>)
                .map_err(|error| error.to_string())
        });
        store.as_ref().map_err(|error| {
            KeynookError::new(format!("Couldn't open Credential Manager: {error}"))
        })
    }

    fn entry(&self, name: &KeyName) -> Result<Entry> {
        let target = format!("{}.{name}", self.service_prefix);
        let modifiers = HashMap::from([("target", target.as_str()), ("persistence", "Local")]);
        Entry::new_in_store_with_modifiers(self.store()?, &target, "keynook", &modifiers).map_err(
            |error| {
                failure(
                    &format!("Couldn't open {name} in Credential Manager"),
                    error,
                )
            },
        )
    }
}

fn failure(what: &str, error: KeyringError) -> KeynookError {
    KeynookError::new(format!("{what}: {error}"))
}

impl SecretStore for CredentialManagerStore {
    fn within(&self, scope: &str) -> Box<dyn SecretStore> {
        Box::new(Self::new(&format!("{}.{scope}", self.service_prefix)))
    }

    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        match self.entry(name)?.get_password() {
            Ok(text) => SecretValue::new(text).map(Some).map_err(|error| {
                KeynookError::with_hint(
                    format!("The credential for {name} holds a value Keynook can't use: {error}"),
                    format!("Replace it with: keynook set {name}"),
                )
            }),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(failure(&format!("Couldn't read {name}"), error)),
        }
    }

    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        self.entry(name)?
            .set_password(value.exposed())
            .map_err(|error| failure(&format!("Couldn't save {name}"), error))
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        match self.entry(name)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(KeyringError::NoEntry) => Ok(false),
            Err(error) => Err(failure(&format!("Couldn't remove {name}"), error)),
        }
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        let lead = format!("{}.", self.service_prefix);
        let pattern = format!("^{}", lead.replace('.', "\\."));
        let spec = HashMap::from([("pattern", pattern.as_str())]);
        let entries = Entry::search_in_store(self.store()?, &spec)
            .map_err(|error| failure("Couldn't list Credential Manager's credentials", error))?;
        Ok(entries
            .iter()
            .filter_map(|entry| entry.get_attributes().ok())
            .filter_map(|attributes| {
                attributes
                    .get("target_name")?
                    .strip_prefix(&lead)
                    .map(str::to_owned)
            })
            .collect())
    }
}

/// Windows Hello: face, fingerprint or the device PIN, Windows's own prompt.
pub struct WindowsHello;

impl Approver for WindowsHello {
    fn approve(&self, request: &Request) -> Approval {
        let available =
            UserConsentVerifier::CheckAvailabilityAsync().and_then(|operation| operation.join());
        match available {
            Ok(UserConsentVerifierAvailability::Available) => {}
            Ok(_) => {
                return Approval::Unavailable(
                    "Windows Hello isn't set up; set up a PIN in Settings > Accounts > Sign-in options".into(),
                );
            }
            Err(error) => {
                return Approval::Unavailable(format!("Windows Hello isn't available ({error})"));
            }
        }
        let message = HSTRING::from(format!("Keynook wants to {}", request.reason()));
        match UserConsentVerifier::RequestVerificationAsync(&message)
            .and_then(|operation| operation.join())
        {
            Ok(UserConsentVerificationResult::Verified) => Approval::Approved,
            Ok(UserConsentVerificationResult::Canceled) => Approval::Denied,
            Ok(other) => Approval::Unavailable(format!(
                "Windows Hello couldn't confirm it's you ({other:?})"
            )),
            Err(error) => Approval::Unavailable(format!("Windows Hello failed ({error})")),
        }
    }
}
