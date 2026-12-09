//! macOS: the login Keychain through `/usr/bin/security`, and Touch ID or the login password
//! through LocalAuthentication for approval.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};

use super::command::{CommandRunner, SystemCommandRunner};
use super::{Platform, account_name};
use crate::approval::{Approval, Approver, Request};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::store::SecretStore;
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    let runner: Arc<dyn CommandRunner> = Arc::new(SystemCommandRunner);
    Platform {
        store: Arc::new(KeychainStore::new(
            &environment.service_prefix,
            &account_name(),
            runner,
        )),
        approver: Arc::new(LocalAuthentication),
        store_name: "Keychain",
    }
}

const SECURITY: &str = "/usr/bin/security";
/// `security` exits with this status when no item matches (errSecItemNotFound).
const ITEM_NOT_FOUND: i32 = 44;
const LOCKED_HINT: &str = "If the login Keychain is locked (over SSH, for example), unlock it with: security unlock-keychain";

/// Keeps values as generic passwords in the login Keychain, one item per key, with the service
/// `<prefix>.<NAME>` and the account name: the same items the Swift version wrote.
///
/// Keynook drives `/usr/bin/security` instead of calling Security.framework. A Keychain item's
/// access list trusts the program that wrote it, and `security` keeps one identity across
/// macOS updates, so reads never prompt. Values reach `security` on stdin, never in its
/// arguments, so they don't show up in `ps`.
pub struct KeychainStore {
    pub service_prefix: String,
    pub account: String,
    runner: Arc<dyn CommandRunner>,
}

impl KeychainStore {
    pub fn new(service_prefix: &str, account: &str, runner: Arc<dyn CommandRunner>) -> Self {
        Self {
            service_prefix: service_prefix.into(),
            account: account.into(),
            runner,
        }
    }

    pub fn service(&self, name: &KeyName) -> String {
        format!("{}.{name}", self.service_prefix)
    }
}

impl SecretStore for KeychainStore {
    fn within(&self, scope: &str) -> Box<dyn SecretStore> {
        Box::new(Self::new(
            &format!("{}.{scope}", self.service_prefix),
            &self.account,
            Arc::clone(&self.runner),
        ))
    }

    fn value(&self, name: &KeyName) -> Result<Option<SecretValue>> {
        // -g rather than -w: -w prints any value that isn't plain ASCII as bare hex, which looks
        // the same as a value that is hex. -g marks hex with 0x.
        let service = self.service(name);
        let result = self.runner.run(
            SECURITY,
            &[
                "find-generic-password",
                "-a",
                &self.account,
                "-s",
                &service,
                "-g",
            ],
            None,
        )?;
        match result.status {
            0 => {
                let text = password_in_find_output(&result.stderr_text()).ok_or_else(|| {
                    KeynookError::new(format!(
                        "Couldn't read {name} from the Keychain: security printed no value."
                    ))
                })?;
                SecretValue::new(text).map(Some).map_err(|error| {
                    KeynookError::with_hint(
                        format!(
                            "The Keychain item for {name} holds a value Keynook can't use: {error}"
                        ),
                        format!("Replace it with: keynook set {name}"),
                    )
                })
            }
            ITEM_NOT_FOUND => Ok(None),
            _ => Err(KeynookError::with_hint(
                format!(
                    "Couldn't read {name} from the Keychain: {}",
                    result.stderr_text()
                ),
                LOCKED_HINT,
            )),
        }
    }

    fn set_value(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        let command = [
            "add-generic-password".to_owned(),
            "-U".into(),
            "-a".into(),
            security_quoted(&self.account),
            "-s".into(),
            security_quoted(&self.service(name)),
            "-l".into(),
            security_quoted(&format!("Keynook: {name}")),
            "-w".into(),
            security_quoted(value.exposed()),
        ]
        .join(" ");
        let result = self
            .runner
            .run(SECURITY, &["-i"], Some(format!("{command}\n").as_bytes()))?;
        if result.status != 0 {
            return Err(KeynookError::with_hint(
                format!(
                    "Couldn't save {name} to the Keychain: {}",
                    result.stderr_text()
                ),
                LOCKED_HINT,
            ));
        }
        // Interactive mode parses the line itself, so read the item back rather than trust the
        // exit status alone.
        if self.value(name)?.as_ref() != Some(value) {
            return Err(KeynookError::with_hint(
                format!(
                    "Saved {name}, but the Keychain returned a different value when read back."
                ),
                format!("Try again: keynook set {name}"),
            ));
        }
        Ok(())
    }

    fn remove_value(&self, name: &KeyName) -> Result<bool> {
        let service = self.service(name);
        let result = self.runner.run(
            SECURITY,
            &[
                "delete-generic-password",
                "-a",
                &self.account,
                "-s",
                &service,
            ],
            None,
        )?;
        match result.status {
            0 => Ok(true),
            ITEM_NOT_FOUND => Ok(false),
            _ => Err(KeynookError::with_hint(
                format!(
                    "Couldn't remove {name} from the Keychain: {}",
                    result.stderr_text()
                ),
                LOCKED_HINT,
            )),
        }
    }

    fn stored_names(&self) -> Result<Vec<String>> {
        // Without -d, dump-keychain lists item attributes only, never their values.
        let result = self.runner.run(SECURITY, &["dump-keychain"], None)?;
        if result.status != 0 {
            return Err(KeynookError::with_hint(
                format!("Couldn't list Keychain items: {}", result.stderr_text()),
                LOCKED_HINT,
            ));
        }
        Ok(service_names_in_dump(
            &result.stdout_text(),
            &self.service_prefix,
            &self.account,
        ))
    }
}

/// Quotes one word for `security -i`, which splits its input line like a shell: double quotes
/// group a word, and a backslash escapes the next character.
fn security_quoted(word: &str) -> String {
    format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The value in `security find-generic-password -g` output: `password: "text"` for printable
/// ASCII, otherwise `password: 0x<hex>` with an escaped copy after it.
pub fn password_in_find_output(output: &str) -> Option<String> {
    let line = output
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("password: "))?;
    if let Some(hex) = line.strip_prefix("0x") {
        let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
        if !digits.len().is_multiple_of(2) {
            return None;
        }
        let bytes: Option<Vec<u8>> = (0..digits.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok())
            .collect();
        return String::from_utf8(bytes?).ok();
    }
    line.strip_prefix('"')?.strip_suffix('"').map(str::to_owned)
}

/// The key names in `security dump-keychain` output whose service starts with `prefix.` and
/// whose account is `account`.
pub fn service_names_in_dump(dump: &str, prefix: &str, account: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut service: Option<String> = None;
    let mut item_account: Option<String> = None;
    let lead = format!("{prefix}.");
    let mut finish = |service: &mut Option<String>, item_account: &mut Option<String>| {
        if let (Some(s), Some(a)) = (service.take(), item_account.take())
            && a == account
            && let Some(name) = s.strip_prefix(&lead)
        {
            names.push(name.to_owned());
        }
    };
    for line in dump.split('\n') {
        if line.starts_with("keychain: ") {
            finish(&mut service, &mut item_account);
        } else if let Some(value) = attribute("svce", line) {
            service = Some(value);
        } else if let Some(value) = attribute("acct", line) {
            item_account = Some(value);
        }
    }
    finish(&mut service, &mut item_account);
    names
}

fn attribute(key: &str, line: &str) -> Option<String> {
    let marker = format!("\"{key}\"<blob>=\"");
    let rest = line.trim_start_matches(' ').strip_prefix(&marker)?;
    rest.strip_suffix('"')
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Touch ID, an Apple Watch, or the login password when neither is there: macOS's own
/// prompt, which a program can't answer.
pub struct LocalAuthentication;

/// LAError codes that mean the person said no.
const USER_CANCEL: isize = -2;
const SYSTEM_CANCEL: isize = -4;
const APP_CANCEL: isize = -9;

#[allow(unsafe_code)]
impl Approver for LocalAuthentication {
    fn approve(&self, request: &Request) -> Approval {
        let policy = LAPolicy::DeviceOwnerAuthentication;
        // SAFETY: LAContext's initializer has no preconditions; the object is used only here.
        let context = unsafe { LAContext::new() };
        // SAFETY: canEvaluatePolicy only reads the context and the policy constant.
        if let Err(error) = unsafe { context.canEvaluatePolicy_error(policy) } {
            return Approval::Unavailable(format!(
                "macOS can't ask for Touch ID or your password here ({})",
                error.localizedDescription()
            ));
        }
        let (sender, receiver) = mpsc::channel::<std::result::Result<(), isize>>();
        let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
            let outcome = if success.as_bool() {
                Ok(())
            } else if error.is_null() {
                Err(0)
            } else {
                // SAFETY: LocalAuthentication passes a valid NSError, or null, for the call.
                Err(unsafe { &*error }.code())
            };
            // The receiver is gone only after a timeout; nobody waits for the answer then.
            let _ = sender.send(outcome);
        });
        let reason = NSString::from_str(&request.reason());
        // SAFETY: the reply block is retained by LocalAuthentication until it has run, and
        // only sends on a channel, which is safe from any thread.
        unsafe { context.evaluatePolicy_localizedReason_reply(policy, &reason, &reply) };
        match receiver.recv_timeout(Duration::from_secs(120)) {
            Ok(Ok(())) => Approval::Approved,
            Ok(Err(USER_CANCEL | SYSTEM_CANCEL | APP_CANCEL)) => Approval::Denied,
            Ok(Err(code)) => {
                Approval::Unavailable(format!("macOS couldn't confirm it's you (error {code})"))
            }
            Err(_) => {
                // SAFETY: invalidate only cancels the pending prompt.
                unsafe { context.invalidate() };
                Approval::Denied
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::command::{ProcessResult, ScriptedRunner};

    #[test]
    fn reads_plain_and_hex_passwords() {
        assert_eq!(
            password_in_find_output("keychain: x\npassword: \"sk-123\"\n").as_deref(),
            Some("sk-123")
        );
        assert_eq!(
            password_in_find_output("password: 0x63C3A9  \"c\\303\\251\"").as_deref(),
            Some("cé")
        );
        assert_eq!(password_in_find_output("nothing"), None);
    }

    #[test]
    fn lists_only_this_prefix_and_account() {
        let dump = concat!(
            "keychain: \"/k\"\n    \"acct\"<blob>=\"me\"\n    \"svce\"<blob>=\"keynook.A_KEY\"\n",
            "keychain: \"/k\"\n    \"acct\"<blob>=\"other\"\n    \"svce\"<blob>=\"keynook.B_KEY\"\n",
            "keychain: \"/k\"\n    \"acct\"<blob>=\"me\"\n    \"svce\"<blob>=\"keynook-dev.C_KEY\"\n",
        );
        assert_eq!(service_names_in_dump(dump, "keynook", "me"), vec!["A_KEY"]);
    }

    #[test]
    fn values_go_on_stdin_quoted_never_in_arguments() {
        let runner = Arc::new(ScriptedRunner::new(vec![
            ProcessResult::default(),
            ProcessResult {
                status: 0,
                stdout: vec![],
                stderr: b"password: \"a \\\"b\\\" c\"".to_vec(),
            },
        ]));
        let store = KeychainStore::new("keynook", "me", runner.clone());
        // The read-back above returns the escaped form security prints; only the first call matters here.
        let _ = store.set_value(
            &SecretValue::new("a \"b\" c").unwrap(),
            &KeyName::new("K").unwrap(),
        );
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls[0].1, vec!["-i"]);
        let line = String::from_utf8(calls[0].2.clone().unwrap()).unwrap();
        assert!(line.ends_with("-w \"a \\\"b\\\" c\"\n"), "{line}");
        assert!(
            calls
                .iter()
                .all(|(_, args, _)| !args.iter().any(|a| a.contains("a \"b")))
        );
    }
}
