//! Windows: Credential Manager for values. Windows has no session environment that isn't
//! written to disk in plain text (user variables live in the registry), so apps don't get keys
//! there; terminals and `keynook run` do. A Task Scheduler task runs at logon, for updates.

use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error as KeyringError};

use super::command::{CommandRunner, SystemCommandRunner};
use super::{AgentStatus, LoginItem, Platform};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::vault::SecretStore;
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    Platform {
        store: Arc::new(CredentialManagerStore::new(&environment.service_prefix)),
        session: None,
        login_item: Box::new(LogonTask { runner: Arc::new(SystemCommandRunner) }),
        store_name: "Credential Manager",
        no_apps_reason: Some(
            "Windows keeps environment variables for apps in the registry in plain text, so Keynook doesn't give keys to apps here. Terminals and keynook run get them.".into(),
        ),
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

const TASK: &str = "Keynook\\Publish";

/// A Task Scheduler task that runs `keynook publish --quiet` at logon.
pub struct LogonTask {
    pub runner: Arc<dyn CommandRunner>,
}

impl LoginItem for LogonTask {
    fn install(&self, executable: &str) -> Result<()> {
        let command = format!("\"{executable}\" publish --quiet");
        let result = self.runner.run(
            "schtasks",
            &[
                "/Create", "/F", "/SC", "ONLOGON", "/RL", "LIMITED", "/TN", TASK, "/TR", &command,
            ],
            None,
        )?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "Task Scheduler couldn't add the logon task: {}",
                result.stderr_text()
            )));
        }
        Ok(())
    }

    fn uninstall(&self) -> Result<bool> {
        if self.status() == AgentStatus::NotInstalled {
            return Ok(false);
        }
        let result = self
            .runner
            .run("schtasks", &["/Delete", "/F", "/TN", TASK], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "Task Scheduler couldn't remove the logon task: {}",
                result.stderr_text()
            )));
        }
        Ok(true)
    }

    fn status(&self) -> AgentStatus {
        let Ok(result) = self
            .runner
            .run("schtasks", &["/Query", "/TN", TASK, "/XML"], None)
        else {
            return AgentStatus::NotInstalled;
        };
        if result.status != 0 {
            return AgentStatus::NotInstalled;
        }
        let text = String::from_utf8_lossy(&result.stdout).replace('\0', "");
        let program = text.find("<Command>").and_then(|start| {
            let rest = &text[start + "<Command>".len()..];
            rest.find("</Command>").map(|end| {
                rest[..end]
                    .trim_matches('"')
                    .replace("&quot;", "")
                    .to_owned()
            })
        });
        AgentStatus::Installed {
            program,
            loaded: true,
        }
    }

    fn location(&self) -> String {
        format!("Task Scheduler: {TASK}")
    }
}
