//! Linux: the Secret Service (GNOME Keyring, KWallet) for values, and a desktop dialog for
//! approval.

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error as KeyringError};

use super::{Platform, account_name};
use crate::approval::{Approval, Approver, Request};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::store::SecretStore;
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    Platform {
        store: Arc::new(SecretServiceStore::new(
            &environment.service_prefix,
            &account_name(),
        )),
        approver: Arc::new(DesktopDialog),
        store_name: "Secret Service",
    }
}

const NO_KEYRING_HINT: &str = "Keynook keeps keys in the Secret Service. Install and start one, such as GNOME Keyring (gnome-keyring) or KWallet, then try again.";

/// Keeps values in the Secret Service's default collection, one item per key, with the
/// attributes `service` = `<prefix>.<NAME>` and `username` = the account.
pub struct SecretServiceStore {
    pub service_prefix: String,
    pub account: String,
    store: std::sync::OnceLock<std::result::Result<Arc<CredentialStore>, String>>,
}

impl SecretServiceStore {
    pub fn new(service_prefix: &str, account: &str) -> Self {
        Self {
            service_prefix: service_prefix.into(),
            account: account.into(),
            store: Default::default(),
        }
    }

    fn store(&self) -> Result<&Arc<CredentialStore>> {
        let store = self.store.get_or_init(|| {
            zbus_secret_service_keyring_store::Store::new()
                .map(|store| store as Arc<CredentialStore>)
                .map_err(|error| error.to_string())
        });
        store.as_ref().map_err(|error| {
            KeynookError::with_hint(
                format!("Couldn't reach the Secret Service: {error}"),
                NO_KEYRING_HINT,
            )
        })
    }

    fn entry(&self, name: &KeyName) -> Result<Entry> {
        let service = format!("{}.{name}", self.service_prefix);
        let label = format!("Keynook: {name}");
        let modifiers = HashMap::from([("label", label.as_str())]);
        Entry::new_in_store_with_modifiers(self.store()?, &service, &self.account, &modifiers)
            .map_err(|error| {
                failure(
                    &format!("Couldn't open {name} in the Secret Service"),
                    error,
                )
            })
    }
}

fn failure(what: &str, error: KeyringError) -> KeynookError {
    match error {
        KeyringError::NoStorageAccess(cause) => KeynookError::with_hint(
            format!("{what}: the keyring is locked or refused access ({cause})."),
            "Unlock your login keyring, then try again.",
        ),
        other => KeynookError::with_hint(format!("{what}: {other}"), NO_KEYRING_HINT),
    }
}

impl SecretStore for SecretServiceStore {
    fn within(&self, scope: &str) -> Box<dyn SecretStore> {
        Box::new(Self::new(
            &format!("{}.{scope}", self.service_prefix),
            &self.account,
        ))
    }

    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        match self.entry(name)?.get_password() {
            Ok(text) => SecretValue::new(text).map(Some).map_err(|error| {
                KeynookError::with_hint(
                    format!("The Secret Service item for {name} holds a value Keynook can't use: {error}"),
                    format!("Replace it with: keynook set {name}"),
                )
            }),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(failure(&format!("Couldn't read {name}"), error)),
        }
    }

    /// Reads each write back: a keyring that has only just started can keep an empty value
    /// for the first item written to it, so a write that didn't take is made again.
    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        let entry = self.entry(name)?;
        for _ in 0..3 {
            entry
                .set_password(value.exposed())
                .map_err(|error| failure(&format!("Couldn't save {name}"), error))?;
            if entry
                .get_password()
                .is_ok_and(|saved| saved == value.exposed())
            {
                return Ok(());
            }
        }
        Err(KeynookError::with_hint(
            format!("The Secret Service didn't keep the value of {name}."),
            "Check that your login keyring is unlocked, then try again.",
        ))
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        match self.entry(name)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(KeyringError::NoEntry) => Ok(false),
            Err(error) => Err(failure(&format!("Couldn't remove {name}"), error)),
        }
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        let spec = HashMap::from([("username", self.account.as_str())]);
        let entries = Entry::search_in_store(self.store()?, &spec)
            .map_err(|error| failure("Couldn't list the Secret Service's items", error))?;
        let lead = format!("{}.", self.service_prefix);
        let mut names = Vec::new();
        for entry in entries {
            let Ok(attributes) = entry.get_attributes() else {
                continue;
            };
            if let Some(name) = attributes
                .get("service")
                .and_then(|s| s.strip_prefix(&lead))
            {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }
}

/// A yes-or-no dialog on the desktop (zenity or kdialog), which a program running commands
/// can't answer. Linux has no common fingerprint or password prompt for programs.
pub struct DesktopDialog;

impl Approver for DesktopDialog {
    fn approve(&self, request: &Request) -> Approval {
        let desktop = ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()));
        if !desktop {
            return Approval::Unavailable(
                "there's no desktop session to show the prompt in".into(),
            );
        }
        let text = format!("Allow Keynook to {}?", request.reason());
        let attempts: [(&str, Vec<String>); 2] = [
            (
                "zenity",
                vec![
                    "--question".into(),
                    "--title=Keynook".into(),
                    format!("--text={text}"),
                    "--ok-label=Allow".into(),
                    "--cancel-label=Deny".into(),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--title".into(),
                    "Keynook".into(),
                    "--yes-label".into(),
                    "Allow".into(),
                    "--no-label".into(),
                    "Deny".into(),
                    "--yesno".into(),
                    text.clone(),
                ],
            ),
        ];
        for (program, arguments) in attempts {
            let status = Command::new(program)
                .args(&arguments)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status.map(|s| s.code()) {
                Ok(Some(0)) => return Approval::Approved,
                Ok(Some(1)) => return Approval::Denied,
                Ok(_) => return Approval::Denied,
                Err(_) => continue,
            }
        }
        Approval::Unavailable("neither zenity nor kdialog is installed to show the prompt".into())
    }
}
