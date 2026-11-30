//! macOS: the login Keychain through `/usr/bin/security`, launchd's session environment, and a
//! launchd agent at login.

use std::path::PathBuf;
use std::sync::Arc;

use super::command::{CommandRunner, ProcessResult, SystemCommandRunner};
use super::{AgentStatus, LoginItem, Platform, account_name};
use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::vault::{SecretStore, SessionEnvironment};
use crate::{KeyName, SecretValue};

pub fn platform(environment: &KeynookEnvironment) -> Platform {
    let runner: Arc<dyn CommandRunner> = Arc::new(SystemCommandRunner);
    Platform {
        store: Arc::new(KeychainStore::new(
            &environment.service_prefix,
            &account_name(),
            runner.clone(),
        )),
        session: Some(Arc::new(LaunchdSession {
            runner: runner.clone(),
        })),
        login_item: Box::new(LaunchAgent::new(&environment.home, runner)),
        store_name: "Keychain",
        no_apps_reason: None,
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

const LAUNCHCTL: &str = "/bin/launchctl";

/// The launchd environment of the login session. Apps opened after a change inherit it; apps
/// that are already running keep the environment they started with.
///
/// `launchctl setenv` takes the value as an argument, so it is visible to `ps` for the moment
/// `launchctl` runs. launchd offers no other way to set a session variable.
pub struct LaunchdSession {
    pub runner: Arc<dyn CommandRunner>,
}

impl SessionEnvironment for LaunchdSession {
    fn value(&self, name: &KeyName) -> Result<Option<String>> {
        let result = self
            .runner
            .run(LAUNCHCTL, &["getenv", name.as_str()], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "launchctl couldn't read {name}: {}",
                result.stderr_text()
            )));
        }
        let text = result.stdout_text();
        let text = text.strip_suffix('\n').unwrap_or(&text);
        Ok((!text.is_empty()).then(|| text.to_owned()))
    }

    fn set(&self, value: &SecretValue, name: &KeyName) -> Result<()> {
        let result =
            self.runner
                .run(LAUNCHCTL, &["setenv", name.as_str(), value.exposed()], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "launchctl couldn't publish {name}: {}",
                result.stderr_text()
            )));
        }
        Ok(())
    }

    fn unset(&self, name: &KeyName) -> Result<()> {
        let result = self
            .runner
            .run(LAUNCHCTL, &["unsetenv", name.as_str()], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "launchctl couldn't remove {name}: {}",
                result.stderr_text()
            )));
        }
        Ok(())
    }
}

/// A launchd agent that runs `keynook publish --quiet` at each login.
pub struct LaunchAgent {
    pub plist_file: PathBuf,
    pub log_file: PathBuf,
    runner: Arc<dyn CommandRunner>,
}

pub const LABEL: &str = "keynook.publish";

impl LaunchAgent {
    pub fn new(home: &std::path::Path, runner: Arc<dyn CommandRunner>) -> Self {
        Self {
            plist_file: home.join(format!("Library/LaunchAgents/{LABEL}.plist")),
            log_file: home.join("Library/Logs/keynook.log"),
            runner,
        }
    }

    fn domain(&self) -> String {
        let uid = self
            .runner
            .run("/usr/bin/id", &["-u"], None)
            .ok()
            .map(|r| r.stdout_text().trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "501".into());
        format!("gui/{uid}")
    }

    pub fn property_list(&self, executable: &str) -> String {
        let escape = |text: &str| {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProcessType</key>
	<string>Background</string>
	<key>ProgramArguments</key>
	<array>
		<string>{}</string>
		<string>publish</string>
		<string>--quiet</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>StandardErrorPath</key>
	<string>{}</string>
</dict>
</plist>
"#,
            escape(executable),
            escape(&self.log_file.display().to_string())
        )
    }
}

/// The program an agent's plist runs: the first string of its ProgramArguments.
pub fn program_in_plist(text: &str) -> Option<String> {
    let after = &text[text.find("<key>ProgramArguments</key>")?..];
    let start = after.find("<string>")? + "<string>".len();
    let end = after[start..].find("</string>")?;
    Some(
        after[start..start + end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

impl LoginItem for LaunchAgent {
    fn install(&self, executable: &str) -> Result<()> {
        let write = || -> std::io::Result<()> {
            if let Some(folder) = self.plist_file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            if let Some(folder) = self.log_file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&self.plist_file, self.property_list(executable))?;
            // launchd would create the log readable by everyone; it holds key names and error text.
            if !self.log_file.exists() {
                std::fs::write(&self.log_file, "")?;
            }
            crate::private_files::set_mode(&self.log_file, 0o600)
        };
        write().map_err(|error| {
            KeynookError::new(format!(
                "Couldn't write {}: {error}",
                self.plist_file.display()
            ))
        })?;
        let domain = self.domain();
        // Unload an earlier copy first; it fails harmlessly when none is loaded.
        self.runner
            .run(LAUNCHCTL, &["bootout", &format!("{domain}/{LABEL}")], None)?;
        let plist = self.plist_file.display().to_string();
        let mut result = ProcessResult::default();
        // launchd can take a moment to finish unloading, and refuses to load the same label
        // until it has, so try a few times.
        for attempt in 1..=5 {
            result = self
                .runner
                .run(LAUNCHCTL, &["bootstrap", &domain, &plist], None)?;
            if result.status == 0 {
                return Ok(());
            }
            if attempt < 5 {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
        Err(KeynookError::new(format!(
            "launchctl couldn't load the login agent: {}",
            result.stderr_text()
        )))
    }

    fn uninstall(&self) -> Result<bool> {
        self.runner.run(
            LAUNCHCTL,
            &["bootout", &format!("{}/{LABEL}", self.domain())],
            None,
        )?;
        if !self.plist_file.exists() {
            return Ok(false);
        }
        std::fs::remove_file(&self.plist_file).map_err(|error| {
            KeynookError::new(format!(
                "Couldn't delete {}: {error}",
                self.plist_file.display()
            ))
        })?;
        Ok(true)
    }

    fn status(&self) -> AgentStatus {
        let Ok(text) = std::fs::read_to_string(&self.plist_file) else {
            return AgentStatus::NotInstalled;
        };
        // Only the exit status is used: launchctl's output for a service can include the
        // environment it runs with, which holds every published key.
        let loaded = self
            .runner
            .run(LAUNCHCTL, &["list", LABEL], None)
            .is_ok_and(|r| r.status == 0);
        AgentStatus::Installed {
            program: program_in_plist(&text),
            loaded,
        }
    }

    fn location(&self) -> String {
        self.plist_file.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::command::ScriptedRunner;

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

    #[test]
    fn the_plist_names_the_program_and_reads_back() {
        let agent = LaunchAgent::new(
            std::path::Path::new("/Users/me"),
            Arc::new(ScriptedRunner::default()),
        );
        let plist = agent.property_list("/opt/homebrew/bin/keynook");
        assert_eq!(
            program_in_plist(&plist).as_deref(),
            Some("/opt/homebrew/bin/keynook")
        );
        assert!(plist.contains("<string>/Users/me/Library/Logs/keynook.log</string>"));
    }
}
