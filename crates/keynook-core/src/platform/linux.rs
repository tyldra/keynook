//! Linux: the Secret Service (GNOME Keyring, KWallet) for values, the systemd user manager's
//! environment for apps, and an XDG autostart entry at login.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error as KeyringError};

use super::command::{CommandRunner, SystemCommandRunner};
use super::{AgentStatus, LoginItem, Platform, account_name};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::vault::{SecretStore, SessionEnvironment};
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    let runner: Arc<dyn CommandRunner> = Arc::new(SystemCommandRunner);
    let session = SystemdSession {
        runner: runner.clone(),
    };
    let reachable = session.is_available();
    Platform {
        store: Arc::new(SecretServiceStore::new(&environment.service_prefix, &account_name())),
        session: reachable.then(|| Arc::new(session) as Arc<dyn SessionEnvironment>),
        login_item: Box::new(Autostart::new(&environment.config_home())),
        store_name: "Secret Service",
        no_apps_reason: (!reachable).then(|| {
            "There's no systemd user session here (as in many containers and WSL), so apps don't get keys. Terminals and keynook run still do.".into()
        }),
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

const SYSTEMCTL: &str = "systemctl";

/// The systemd user manager's environment, which the desktop session imports at login and
/// which programs started through systemd or D-Bus inherit. Like launchctl setenv on macOS, a
/// value is passed as an argument for the moment `systemctl` runs; nothing is written to disk.
pub struct SystemdSession {
    pub runner: Arc<dyn CommandRunner>,
}

impl SystemdSession {
    fn is_available(&self) -> bool {
        self.runner
            .run(SYSTEMCTL, &["--user", "show-environment"], None)
            .is_ok_and(|r| r.status == 0)
    }
}

impl SessionEnvironment for SystemdSession {
    fn value(&self, name: &KeyName) -> Result<Option<String>> {
        let result = self
            .runner
            .run(SYSTEMCTL, &["--user", "show-environment"], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "systemctl couldn't read {name}: {}",
                result.stderr_text()
            )));
        }
        Ok(value_in_environment(&result.stdout_text(), name.as_str()))
    }

    fn set(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        let assignment = format!("{name}={}", value.exposed());
        let result =
            self.runner
                .run(SYSTEMCTL, &["--user", "set-environment", &assignment], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "systemctl couldn't publish {name}: {}",
                result.stderr_text()
            )));
        }
        // Programs D-Bus starts get it too; this fails harmlessly where the tool isn't installed.
        let _ = self
            .runner
            .run("dbus-update-activation-environment", &[&assignment], None);
        Ok(())
    }

    fn unset(&self, name: &KeyName) -> Result<()> {
        let result = self.runner.run(
            SYSTEMCTL,
            &["--user", "unset-environment", name.as_str()],
            None,
        )?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "systemctl couldn't remove {name}: {}",
                result.stderr_text()
            )));
        }
        Ok(())
    }
}

/// A variable's value in `systemctl --user show-environment` output, which prints
/// `NAME=value`, or `NAME=$'…'` with C escapes for a value with unusual characters.
pub fn value_in_environment(output: &str, name: &str) -> Option<String> {
    let raw = output
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
    let Some(quoted) = raw.strip_prefix("$'").and_then(|r| r.strip_suffix('\'')) else {
        return Some(raw.to_owned());
    };
    let mut value = String::new();
    let mut characters = quoted.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            value.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => value.push('\n'),
            Some('t') => value.push('\t'),
            Some('x') => {
                let hex: String = characters.by_ref().take(2).collect();
                value.push(u8::from_str_radix(&hex, 16).map(char::from).unwrap_or('?'));
            }
            Some(other) => value.push(other),
            None => {}
        }
    }
    Some(value)
}

/// An XDG autostart entry that runs `keynook publish --quiet` when the desktop session starts.
pub struct Autostart {
    pub file: PathBuf,
}

impl Autostart {
    pub fn new(config_home: &std::path::Path) -> Self {
        Self {
            file: config_home
                .join("autostart")
                .join("keynook-publish.desktop"),
        }
    }

    pub fn entry(executable: &str) -> String {
        let quoted = format!(
            "\"{}\"",
            executable.replace('\\', "\\\\").replace('"', "\\\"")
        );
        format!(
            "[Desktop Entry]\nType=Application\nName=Keynook\nComment=Gives your keys to the apps you open\nExec={quoted} publish --quiet\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n"
        )
    }
}

/// The program an autostart entry runs.
pub fn program_in_entry(text: &str) -> Option<String> {
    let exec = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
    if let Some(rest) = exec.strip_prefix('"') {
        let end = rest.find("\" ")?;
        return Some(rest[..end].replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    exec.split_whitespace().next().map(str::to_owned)
}

impl LoginItem for Autostart {
    fn install(&self, executable: &str) -> Result<()> {
        let write = || -> std::io::Result<()> {
            if let Some(folder) = self.file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&self.file, Self::entry(executable))
        };
        write().map_err(|error| {
            KeynookError::new(format!("Couldn't write {}: {error}", self.file.display()))
        })?;
        // Runs once now, as launchd does on macOS, so apps opened from now on get the keys.
        let _ = std::process::Command::new(executable)
            .args(["publish", "--quiet"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        Ok(())
    }

    fn uninstall(&self) -> Result<bool> {
        if !self.file.exists() {
            return Ok(false);
        }
        std::fs::remove_file(&self.file).map_err(|error| {
            KeynookError::new(format!("Couldn't delete {}: {error}", self.file.display()))
        })?;
        Ok(true)
    }

    fn status(&self) -> AgentStatus {
        match std::fs::read_to_string(&self.file) {
            Ok(text) => AgentStatus::Installed {
                program: program_in_entry(&text),
                loaded: true,
            },
            Err(_) => AgentStatus::NotInstalled,
        }
    }

    fn location(&self) -> String {
        self.file.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_and_escaped_values() {
        let output = "HOME=/home/me\nA_KEY=plain value\nB_KEY=$'it\\'s\\ttab\\x41'\n";
        assert_eq!(
            value_in_environment(output, "A_KEY").as_deref(),
            Some("plain value")
        );
        assert_eq!(
            value_in_environment(output, "B_KEY").as_deref(),
            Some("it's\ttabA")
        );
        assert_eq!(value_in_environment(output, "A"), None);
    }

    #[test]
    fn the_autostart_entry_names_the_program() {
        let entry = Autostart::entry("/home/me/my \"tools\"/keynook");
        assert_eq!(
            program_in_entry(&entry).as_deref(),
            Some("/home/me/my \"tools\"/keynook")
        );
    }
}
