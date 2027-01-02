//! Keys shared with every program. They live in the login session (launchd on macOS, the
//! systemd user manager on Linux), set when a key changes and again at each login by a login
//! item, so every app and terminal opened afterwards inherits them at no cost.
//!
//! Each publish also puts a new token in the session and in `session` in Keynook's folder. The
//! marked block in the shell's startup file compares the two with shell builtins, and asks
//! Keynook for the keys only when they differ: over SSH, in an app opened before the login item
//! ran, or after a key changed since the app opened. Windows has no session channel that keeps
//! values out of plain text, so its block always asks.
//!
//! Nothing is shared until the person shares a key, and the block and the login item exist
//! only while at least one key is shared. The block's markers differ from the 0.x block that
//! `legacy` removes, so updates never take it for a leftover.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::platform::command::CommandRunner;
use crate::private_files::write_private;
use crate::{KeyName, SecretValue};

pub const BEGIN: &str = "# >>> keynook shared keys >>>";
pub const END: &str = "# <<< keynook shared keys <<<";
/// The macOS login item's label.
pub const LOGIN_ITEM_LABEL: &str = "keynook.shared";
/// The variable that tells a shell the login session already holds the shared keys.
pub const SESSION_VARIABLE: &str = "KEYNOOK_SESSION";

/// Where the token of the last publish is kept. A shell whose `KEYNOOK_SESSION` matches it
/// already has the shared keys.
pub fn session_file(environment: &KeynookEnvironment) -> PathBuf {
    environment.config_directory.join("session")
}

/// The token of the last publish that reached the session, if any.
pub fn session_token(environment: &KeynookEnvironment) -> Option<String> {
    std::fs::read_to_string(session_file(environment))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|token| !token.is_empty())
}

/// A token unlikely to repeat: it only has to differ from the last one, not be secret.
pub(crate) fn new_token() -> String {
    use sha2::{Digest, Sha256};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    Sha256::digest(format!("{nanos}:{}", std::process::id()))
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether this system has a login session Keynook can put keys in.
const HAS_SESSION: bool = cfg!(any(target_os = "macos", target_os = "linux"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
    PowerShell,
}

impl Shell {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "zsh" => Some(Self::Zsh),
            "bash" | "sh" => Some(Self::Bash),
            "fish" => Some(Self::Fish),
            "powershell" | "pwsh" => Some(Self::PowerShell),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Zsh => "zsh",
            Self::Bash => "bash",
            Self::Fish => "fish",
            Self::PowerShell => "powershell",
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct SharedFile {
    keys: BTreeSet<KeyName>,
}

/// Which keys are shared, in `shared.json` in Keynook's folder.
pub struct SharedKeys {
    file: PathBuf,
}

impl SharedKeys {
    pub fn new(config_directory: &Path) -> Self {
        Self {
            file: config_directory.join("shared.json"),
        }
    }

    /// The shared keys; a missing or unreadable file shares nothing.
    pub fn load(&self) -> BTreeSet<KeyName> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice::<SharedFile>(&data).ok())
            .map(|file| file.keys)
            .unwrap_or_default()
    }

    pub fn save(&self, keys: &BTreeSet<KeyName>) -> Result<()> {
        let mut data =
            serde_json::to_vec_pretty(&SharedFile { keys: keys.clone() }).map_err(|error| {
                KeynookError::new(format!("Couldn't save the shared keys: {error}"))
            })?;
        data.push(b'\n');
        write_private(&self.file, &data)
            .map_err(|error| KeynookError::new(format!("Couldn't save the shared keys: {error}")))
    }
}

/// The lines that set `values` in `shell`, each value quoted so the shell reads it as is, and
/// then `token` as `KEYNOOK_SESSION`, so shells started from this one don't ask again.
pub fn exports(shell: Shell, values: &[(KeyName, SecretValue)], token: Option<&str>) -> String {
    let mut out = String::new();
    let pairs = values
        .iter()
        .map(|(name, value)| (name.as_str(), value.exposed()))
        .chain(token.map(|token| (SESSION_VARIABLE, token)));
    for (name, value) in pairs {
        let line = match shell {
            Shell::Zsh | Shell::Bash => {
                format!("export {name}='{}'", value.replace('\'', "'\\''"))
            }
            Shell::Fish => format!(
                "set -gx {name} '{}'",
                value.replace('\\', "\\\\").replace('\'', "\\'")
            ),
            Shell::PowerShell => format!("$env:{name} = '{}'", value.replace('\'', "''")),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// How the block starts Keynook: `keynook` on the PATH, or for a preview copy this program
/// with its own prefix and folder, so a preview never reads the real keys.
pub fn launcher(environment: &KeynookEnvironment, executable: &str) -> String {
    if !environment.is_preview() {
        return "keynook".into();
    }
    format!(
        "env KEYNOOK_SERVICE_PREFIX={} KEYNOOK_CONFIG_DIR={} {}",
        quote(&environment.service_prefix),
        quote(&environment.config_directory.to_string_lossy()),
        quote(executable)
    )
}

/// How the login item starts Keynook: this program by its full path, since the login
/// session's PATH doesn't reach where Keynook is usually installed.
pub fn login_launcher(environment: &KeynookEnvironment, executable: &str) -> String {
    if environment.is_preview() {
        launcher(environment, executable)
    } else {
        quote(executable)
    }
}

/// Points an existing login item at this program again, as after an update that moved it.
pub fn refresh_login_item(environment: &KeynookEnvironment, executable: &str) {
    if environment.is_preview() && !environment.home_is_stand_in() {
        return;
    }
    let Some(file) = login_item_file(environment) else {
        return;
    };
    let Ok(current) = std::fs::read_to_string(&file) else {
        return;
    };
    let text = login_item_text(&login_launcher(environment, executable));
    if current != text {
        let _ = std::fs::write(&file, text);
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Quotes `text` for fish, where a single-quoted string escapes \\ and \' itself.
fn fish_quote(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Brings each startup file's block, and the login item, to this version's text, as after an
/// update. Only files that already hold a block change. Returns what went wrong.
pub fn refresh(
    environment: &KeynookEnvironment,
    zdotdir: Option<&str>,
    executable: &str,
) -> Vec<String> {
    let preview = environment.is_preview();
    if preview && !environment.home_is_stand_in() {
        return Vec::new();
    }
    let launcher = launcher(environment, executable);
    let mut problems = Vec::new();
    for file in every_startup_file(environment, zdotdir) {
        if preview && !file.starts_with(&environment.home) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Some(shell) = shell_of(&file).filter(|_| text.contains(BEGIN)) else {
            continue;
        };
        if let Err(error) = write_block(&file, &block_for(shell, &launcher, environment)) {
            problems.push(format!(
                "Couldn't update the block in {}: {error}",
                environment.display(&file)
            ));
        }
    }
    refresh_login_item(environment, executable);
    problems
}

/// The shell a startup file belongs to.
fn shell_of(file: &Path) -> Option<Shell> {
    let name = file.file_name()?.to_str()?;
    Some(match name {
        ".zshrc" => Shell::Zsh,
        ".bash_profile" | ".bashrc" => Shell::Bash,
        "keynook.fish" => Shell::Fish,
        _ if name.ends_with(".ps1") => Shell::PowerShell,
        _ => return None,
    })
}

/// The marked block for `shell`'s startup file. On zsh, bash and fish it reads the session
/// token and compares it with `KEYNOOK_SESSION` using builtins only, and runs Keynook only
/// when they differ, so a terminal opened after login starts no process for it. Then the hook
/// that loads a project's keys inside its folder (see `shells`).
pub fn block(shell: Shell, launcher: &str, session: &Path, projects: &Path) -> String {
    let session = session.to_string_lossy();
    let line = match shell {
        Shell::Zsh | Shell::Bash => {
            let ask = if launcher == "keynook" {
                format!(
                    "command -v keynook >/dev/null 2>&1 && eval \"$(keynook __shared {} 2>/dev/null)\"",
                    shell.name()
                )
            } else {
                format!(
                    "eval \"$({launcher} __shared {} 2>/dev/null)\"",
                    shell.name()
                )
            };
            format!(
                "__keynook_session=\n{{ read -r __keynook_session < {}; }} 2>/dev/null\nif [ -z \"$__keynook_session\" ] || [ \"${{{SESSION_VARIABLE}-}}\" != \"$__keynook_session\" ]; then\n  {ask}\nfi\nunset __keynook_session",
                quote(&session)
            )
        }
        Shell::Fish => format!(
            "set -l __keynook_session\ntest -r {path}; and read __keynook_session < {path}\nif test -z \"$__keynook_session\"; or test \"${SESSION_VARIABLE}\" != \"$__keynook_session\"\n    {launcher} __shared fish 2>/dev/null | source\nend",
            path = fish_quote(&session)
        ),
        Shell::PowerShell => format!(
            "if (Get-Command keynook -ErrorAction SilentlyContinue) {{ {launcher} __shared powershell | Out-String | Invoke-Expression }}"
        ),
    };
    match crate::shells::hook(shell, launcher, projects) {
        Some(hook) => format!("{BEGIN}\n{line}\n{hook}\n{END}\n"),
        None => format!("{BEGIN}\n{line}\n{END}\n"),
    }
}

/// The block for this Keynook's own session token and project list.
pub fn block_for(shell: Shell, launcher: &str, environment: &KeynookEnvironment) -> String {
    block(
        shell,
        launcher,
        &session_file(environment),
        &crate::shells::file(environment),
    )
}

/// The startup files that get the block: each shell's that exists, and the login shell's
/// even when it doesn't yet.
pub fn startup_files(
    environment: &KeynookEnvironment,
    zdotdir: Option<&str>,
    login_shell: Option<&str>,
) -> Vec<(PathBuf, Shell)> {
    let home = &environment.home;
    let login = login_shell
        .and_then(|path| Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .and_then(Shell::parse);
    if cfg!(windows) {
        return vec![(
            home.join("Documents/PowerShell/Microsoft.PowerShell_profile.ps1"),
            Shell::PowerShell,
        )];
    }
    let zsh = zdotdir
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone())
        .join(".zshrc");
    let bash = if cfg!(target_os = "macos") {
        home.join(".bash_profile")
    } else {
        home.join(".bashrc")
    };
    let fish_folder = environment.config_home().join("fish");
    let mut files = Vec::new();
    if zsh.exists() || login == Some(Shell::Zsh) {
        files.push((zsh, Shell::Zsh));
    }
    if bash.exists() || login == Some(Shell::Bash) {
        files.push((bash, Shell::Bash));
    }
    if fish_folder.exists() || login == Some(Shell::Fish) {
        files.push((fish_folder.join("conf.d/keynook.fish"), Shell::Fish));
    }
    files
}

/// Every file that may hold the block, for removing it.
fn every_startup_file(environment: &KeynookEnvironment, zdotdir: Option<&str>) -> Vec<PathBuf> {
    let home = &environment.home;
    let mut files = vec![
        home.join(".zshrc"),
        home.join(".bash_profile"),
        home.join(".bashrc"),
        environment.config_home().join("fish/conf.d/keynook.fish"),
        home.join("Documents/PowerShell/Microsoft.PowerShell_profile.ps1"),
    ];
    if let Some(dir) = zdotdir.filter(|d| !d.is_empty()) {
        files.push(PathBuf::from(dir).join(".zshrc"));
    }
    files
}

/// Puts `text` in `file` in place of an older block, or at its end. Fish's file is Keynook's
/// own and holds only the block. Says whether the file changed.
pub fn write_block(file: &Path, text: &str) -> std::io::Result<bool> {
    let current = match std::fs::read_to_string(file) {
        Ok(current) => current,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut next = if is_own_file(file) {
        String::new()
    } else {
        strip_block(&current)?
    };
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() && !next.ends_with("\n\n") {
        next.push('\n');
    }
    next.push_str(text);
    if next == current {
        return Ok(false);
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(file, next)?;
    Ok(true)
}

/// Takes the block out of `file`, keeping the rest as it was; Fish's own file goes. Says
/// whether the file changed.
pub fn remove_block(file: &Path) -> std::io::Result<bool> {
    let current = match std::fs::read_to_string(file) {
        Ok(current) => current,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !current.contains(BEGIN) {
        return Ok(false);
    }
    if is_own_file(file) {
        std::fs::remove_file(file)?;
        return Ok(true);
    }
    std::fs::write(file, strip_block(&current)?)?;
    Ok(true)
}

fn is_own_file(file: &Path) -> bool {
    file.file_name().is_some_and(|name| name == "keynook.fish")
}

/// `text` without the block, and without the blank line written before it. An error when the
/// block's last line is gone: what follows its first line may be the person's own.
fn strip_block(text: &str) -> std::io::Result<String> {
    let Some(start) = text.find(BEGIN) else {
        return Ok(text.to_owned());
    };
    let end = text[start..]
        .find(END)
        .map(|at| start + at + END.len())
        .ok_or_else(|| unclosed(END))?;
    let end = if text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    let mut before = text[..start].to_owned();
    if before.ends_with("\n\n") {
        before.pop();
    }
    Ok(before + &text[end..])
}

/// A block whose closing line, `end`, someone deleted.
pub(crate) fn unclosed(end: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("the Keynook block has no \"{end}\" line. Put it back, or delete the block"),
    )
}

/// The login item's file: a LaunchAgent on macOS, an autostart entry on Linux.
pub fn login_item_file(environment: &KeynookEnvironment) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(
            environment
                .home
                .join(format!("Library/LaunchAgents/{LOGIN_ITEM_LABEL}.plist")),
        )
    } else if cfg!(target_os = "linux") {
        Some(
            environment
                .config_home()
                .join("autostart/keynook-shared.desktop"),
        )
    } else {
        None
    }
}

/// What the login item's file holds: run `launcher __shared session` at login.
pub fn login_item_text(launcher: &str) -> String {
    if cfg!(target_os = "macos") {
        let arguments: String = ["/bin/sh", "-c", &format!("{launcher} __shared session")]
            .iter()
            .map(|a| format!("    <string>{}</string>\n", xml(a)))
            .collect();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{LOGIN_ITEM_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n"
        )
    } else {
        format!(
            "[Desktop Entry]\nType=Application\nName=Keynook shared keys\nExec=/bin/sh -c \"{} __shared session\"\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            launcher.replace('"', "\\\"")
        )
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Gives the login session `values`, so apps and terminals opened from now on get them, takes
/// `unshared` back out, and marks the session with a new token so shells know they have the
/// keys. Without values it takes the token out too. When anything fails no token is left, so
/// shells ask Keynook instead of trusting a session that is out of date. Returns what failed.
pub fn publish(
    environment: &KeynookEnvironment,
    values: &[(KeyName, SecretValue)],
    unshared: &[KeyName],
    runner: &dyn CommandRunner,
) -> Vec<String> {
    let file = session_file(environment);
    let unshared: Vec<&str> = unshared.iter().map(KeyName::as_str).collect();
    unset_session(&unshared, runner);
    let mut problems = set_session(
        values
            .iter()
            .map(|(name, value)| (name.as_str(), value.exposed())),
        runner,
    );
    if values.is_empty() || !HAS_SESSION {
        unset_session(&[SESSION_VARIABLE], runner);
        let _ = std::fs::remove_file(&file);
        return problems;
    }
    if problems.is_empty() {
        let token = new_token();
        problems.extend(set_session([(SESSION_VARIABLE, token.as_str())], runner));
        if problems.is_empty() {
            if let Err(error) = write_private(&file, format!("{token}\n").as_bytes()) {
                problems.push(format!(
                    "Couldn't save {}: {error}",
                    environment.display(&file)
                ));
            }
            return problems;
        }
    }
    let _ = std::fs::remove_file(&file);
    problems
}

/// Gives apps opened from now on these values, through the login session.
fn set_session<'a>(
    values: impl IntoIterator<Item = (&'a str, &'a str)>,
    runner: &dyn CommandRunner,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, value) in values {
        let result = if cfg!(target_os = "macos") {
            runner.run("/bin/launchctl", &["setenv", name, value], None)
        } else if cfg!(target_os = "linux") {
            runner.run(
                "systemctl",
                &["--user", "set-environment", &format!("{name}={value}")],
                None,
            )
        } else {
            continue;
        };
        if !result.is_ok_and(|r| r.status == 0) {
            problems.push(format!(
                "Couldn't give {name} to apps through the login session."
            ));
        }
    }
    problems
}

/// Takes these names back out of the login session.
fn unset_session(names: &[&str], runner: &dyn CommandRunner) {
    for name in names {
        if cfg!(target_os = "macos") {
            let _ = runner.run("/bin/launchctl", &["unsetenv", name], None);
        } else if cfg!(target_os = "linux") {
            let _ = runner.run("systemctl", &["--user", "unset-environment", name], None);
        }
    }
}

/// Where things are when sharing is set up or taken down.
pub struct Place<'a> {
    pub environment: &'a KeynookEnvironment,
    /// This program, for a preview's block and the login item.
    pub executable: &'a str,
    pub zdotdir: Option<&'a str>,
    pub login_shell: Option<&'a str>,
}

/// What a change to sharing did, and what failed.
#[derive(Debug, Default)]
pub struct Applied {
    pub done: Vec<String>,
    pub problems: Vec<String>,
}

/// Puts the block in the startup files while it's needed (a shared key, or a project whose
/// shells load its keys), and takes it out otherwise. `shared` says whether keys are shared.
fn write_blocks(place: &Place, shared: bool, applied: &mut Applied) {
    let environment = place.environment;
    let preview = environment.is_preview();
    let inside = |file: &Path| !preview || file.starts_with(&environment.home);
    let launcher = launcher(environment, place.executable);
    if !shared && !crate::shells::any(environment) {
        for file in every_startup_file(environment, place.zdotdir) {
            if !inside(&file) {
                continue;
            }
            match remove_block(&file) {
                Ok(true) => applied.done.push(format!(
                    "Removed the block from {}",
                    environment.display(&file)
                )),
                Ok(false) => {}
                Err(error) => applied.problems.push(format!(
                    "Couldn't remove the block from {}: {error}",
                    environment.display(&file)
                )),
            }
        }
        return;
    }
    for (file, shell) in startup_files(environment, place.zdotdir, place.login_shell) {
        if !inside(&file) {
            continue;
        }
        match write_block(&file, &block_for(shell, &launcher, environment)) {
            Ok(true) => applied
                .done
                .push(format!("Added a block to {}", environment.display(&file))),
            Ok(false) => {}
            Err(error) => applied.problems.push(format!(
                "Couldn't write {}: {error}",
                environment.display(&file)
            )),
        }
    }
}

/// Brings the startup files' block in line after a project starts or stops loading its keys
/// in shells. `shared` says whether any key is shared.
pub fn sync_blocks(place: &Place, shared: bool) -> Applied {
    let mut applied = Applied::default();
    let environment = place.environment;
    if !environment.is_preview() || environment.home_is_stand_in() {
        write_blocks(place, shared, &mut applied);
    }
    applied
}

/// Makes the startup files, the login item and the login session match the shared keys, and
/// takes `unshared` back out of the session. When their values can't be read, as with a locked
/// keyring, everything else stays as it is: no value read isn't the same as nothing shared.
pub fn sync(
    keynook: &crate::Keynook,
    place: &Place,
    unshared: &[KeyName],
    runner: &dyn CommandRunner,
) -> Applied {
    match keynook.shared_values() {
        Ok(values) => apply(place, &values, unshared, runner),
        Err(error) => {
            if !place.environment.is_preview() {
                let unshared: Vec<&str> = unshared.iter().map(KeyName::as_str).collect();
                unset_session(&unshared, runner);
            }
            Applied {
                done: Vec::new(),
                problems: vec![format!(
                    "Couldn't read your shared keys, so new terminals and apps may not match them yet: {}",
                    error.message
                )],
            }
        }
    }
}

/// Makes the startup files, the login item and the login session match the shared keys.
/// `values` are the shared keys' values; `unshared` the names to take back out of the
/// session. A preview copy changes files only under a stand-in home folder, and never the
/// login session.
pub fn apply(
    place: &Place,
    values: &[(KeyName, SecretValue)],
    unshared: &[KeyName],
    runner: &dyn CommandRunner,
) -> Applied {
    let mut applied = Applied::default();
    let environment = place.environment;
    let preview = environment.is_preview();
    let may_change_home = !preview || environment.home_is_stand_in();
    // A preview changes files only inside its stand-in home, wherever ZDOTDIR or
    // XDG_CONFIG_HOME point.
    let inside = |file: &Path| !preview || file.starts_with(&environment.home);
    if may_change_home {
        write_blocks(place, !values.is_empty(), &mut applied);
        if let Some(file) = login_item_file(environment).filter(|file| inside(file)) {
            if values.is_empty() {
                if std::fs::remove_file(&file).is_ok() {
                    applied
                        .done
                        .push(format!("Removed {}", environment.display(&file)));
                }
            } else {
                let text = login_item_text(&login_launcher(environment, place.executable));
                if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
                    let written = file
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(&file, text));
                    match written {
                        Ok(()) => applied
                            .done
                            .push(format!("Added {}", environment.display(&file))),
                        Err(error) => applied.problems.push(format!(
                            "Couldn't write {}: {error}",
                            environment.display(&file)
                        )),
                    }
                }
            }
        }
    }
    if !preview {
        applied
            .problems
            .extend(publish(environment, values, unshared, runner));
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> SecretValue {
        SecretValue::new(text).unwrap()
    }

    fn name(text: &str) -> KeyName {
        KeyName::new(text).unwrap()
    }

    #[test]
    fn exports_quote_values_for_each_shell() {
        let values = [(name("A_KEY"), value("it's $HOME \\ \"x\""))];
        assert_eq!(
            exports(Shell::Zsh, &values, None),
            "export A_KEY='it'\\''s $HOME \\ \"x\"'\n"
        );
        assert_eq!(
            exports(Shell::Fish, &values, None),
            "set -gx A_KEY 'it\\'s $HOME \\\\ \"x\"'\n"
        );
        assert_eq!(
            exports(Shell::PowerShell, &values, None),
            "$env:A_KEY = 'it''s $HOME \\ \"x\"'\n"
        );
    }

    #[test]
    fn exports_end_with_the_session_token() {
        let values = [(name("A_KEY"), value("a-value"))];
        assert_eq!(
            exports(Shell::Zsh, &values, Some("abc123")),
            "export A_KEY='a-value'\nexport KEYNOOK_SESSION='abc123'\n"
        );
    }

    /// Runs `shell` on the block, with `KEYNOOK_SESSION` set to `inherited` and the token
    /// file holding `token`. Says whether Keynook was asked, and what the shell then had.
    #[cfg(unix)]
    fn run_block(
        shell: Shell,
        program: &str,
        inherited: Option<&str>,
        token: Option<&str>,
    ) -> Option<(bool, String)> {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let session = folder.path().join("my session");
        if let Some(token) = token {
            std::fs::write(&session, format!("{token}\n")).unwrap();
        }
        let asked = folder.path().join("asked");
        let fake = folder.path().join("keynook");
        let export = match shell {
            Shell::Fish => "set -gx FROM_KEYNOOK yes",
            _ => "export FROM_KEYNOOK=yes",
        };
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\ntouch {}\necho '{export}'\n",
                quote(&asked.to_string_lossy())
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let file = folder.path().join("block");
        std::fs::write(
            &file,
            block(
                shell,
                &quote(&fake.to_string_lossy()),
                &session,
                &folder.path().join("shells"),
            ),
        )
        .unwrap();
        let (flags, script): (&[&str], String) = match shell {
            Shell::Zsh => (
                &["-f", "-c"],
                format!(
                    ". {}; echo \"${{FROM_KEYNOOK-none}}\"",
                    quote(&file.to_string_lossy())
                ),
            ),
            Shell::Bash => (
                &["--noprofile", "--norc", "-c"],
                format!(
                    ". {}; echo \"${{FROM_KEYNOOK-none}}\"",
                    quote(&file.to_string_lossy())
                ),
            ),
            Shell::Fish => (
                &["--no-config", "-c"],
                format!(
                    "source {}; set -q FROM_KEYNOOK; and echo $FROM_KEYNOOK; or echo none",
                    fish_quote(&file.to_string_lossy())
                ),
            ),
            Shell::PowerShell => return None,
        };
        let mut command = std::process::Command::new(program);
        command
            .args(flags)
            .arg(script)
            .env_remove("KEYNOOK_SESSION")
            .env_remove("FROM_KEYNOOK");
        if let Some(inherited) = inherited {
            command.env("KEYNOOK_SESSION", inherited);
        }
        let output = command.output().ok()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.is_empty(), "the block prints nothing: {stderr}");
        Some((
            asked.exists(),
            String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        ))
    }

    #[cfg(unix)]
    #[test]
    fn the_block_asks_keynook_only_when_the_session_is_out_of_date() {
        let shells = [
            (Shell::Zsh, "zsh"),
            (Shell::Bash, "bash"),
            (Shell::Fish, "fish"),
        ];
        let mut ran = 0;
        for (shell, program) in shells {
            // A shell that isn't installed here is skipped; zsh and bash are on every Mac.
            let Some(current) = run_block(shell, program, Some("abc123"), Some("abc123")) else {
                continue;
            };
            ran += 1;
            assert_eq!(
                current,
                (false, "none".into()),
                "{program}: the session has the keys"
            );
            assert_eq!(
                run_block(shell, program, Some("old"), Some("abc123")).unwrap(),
                (true, "yes".into()),
                "{program}: a key changed since this app opened"
            );
            assert_eq!(
                run_block(shell, program, None, Some("abc123")).unwrap(),
                (true, "yes".into()),
                "{program}: nothing from the session, as over SSH"
            );
            assert_eq!(
                run_block(shell, program, Some("abc123"), None).unwrap(),
                (true, "yes".into()),
                "{program}: no token saved, so the session can't be trusted"
            );
        }
        assert!(
            ran > 0 || cfg!(not(target_os = "macos")),
            "zsh and bash are on every Mac"
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn publishing_marks_the_session_after_the_keys_are_in() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let runner = crate::platform::command::ScriptedRunner::default();
        let problems = publish(
            &environment,
            &[(name("A_KEY"), value("a-value"))],
            &[name("OLD_KEY")],
            &runner,
        );
        assert!(problems.is_empty(), "{problems:?}");
        let calls: Vec<String> = runner
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|(_, arguments, _)| arguments.join(" "))
            .collect();
        let token = session_token(&environment).expect("a token is saved");
        assert!(
            calls[0].contains("OLD_KEY") && calls[0].contains("unset"),
            "{calls:?}"
        );
        assert!(
            calls[1].contains("A_KEY") && calls[1].contains("a-value"),
            "{calls:?}"
        );
        assert!(
            calls[2].contains(&format!(
                "KEYNOOK_SESSION{}{token}",
                if cfg!(target_os = "macos") { " " } else { "=" }
            )),
            "{calls:?}"
        );
        assert_eq!(calls.len(), 3);

        // The next publish gets a new token, so shells opened earlier catch up.
        publish(
            &environment,
            &[(name("A_KEY"), value("b-value"))],
            &[],
            &runner,
        );
        assert_ne!(session_token(&environment).unwrap(), token);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_failed_publish_leaves_no_token_so_shells_ask() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        std::fs::create_dir_all(&environment.config_directory).unwrap();
        std::fs::write(session_file(&environment), "old\n").unwrap();
        let runner = crate::platform::command::ScriptedRunner::new(vec![
            crate::platform::command::ProcessResult {
                status: 1,
                ..Default::default()
            },
        ]);
        let problems = publish(
            &environment,
            &[(name("A_KEY"), value("a-value"))],
            &[],
            &runner,
        );
        assert_eq!(problems.len(), 1);
        assert_eq!(session_token(&environment), None);
        assert_eq!(
            runner.calls.lock().unwrap().len(),
            1,
            "no token goes in after a failure"
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn publishing_nothing_takes_the_token_out() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        std::fs::create_dir_all(&environment.config_directory).unwrap();
        std::fs::write(session_file(&environment), "old\n").unwrap();
        let runner = crate::platform::command::ScriptedRunner::default();
        assert!(publish(&environment, &[], &[name("A_KEY")], &runner).is_empty());
        assert_eq!(session_token(&environment), None);
        let calls = runner.calls.lock().unwrap();
        assert!(
            calls
                .last()
                .unwrap()
                .1
                .iter()
                .any(|a| a == "KEYNOOK_SESSION")
        );
    }

    #[test]
    fn the_block_goes_in_once_and_comes_out_leaving_the_rest() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".zshrc");
        std::fs::write(&file, "export EDITOR=vim\nalias ll=ls\n").unwrap();
        let text = block(
            Shell::Zsh,
            "keynook",
            &home.path().join("session"),
            &home.path().join("shells"),
        );
        assert!(write_block(&file, &text).unwrap());
        assert!(
            !write_block(&file, &text).unwrap(),
            "a second write changes nothing"
        );
        let written = std::fs::read_to_string(&file).unwrap();
        assert_eq!(written.matches(BEGIN).count(), 1);
        assert!(written.starts_with("export EDITOR=vim\nalias ll=ls\n"));
        assert!(written.contains("keynook __shared zsh"));
        assert!(remove_block(&file).unwrap());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "export EDITOR=vim\nalias ll=ls\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_store_that_cant_be_read_doesnt_count_as_nothing_shared() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let store = crate::store::MemoryStore::with(&[("A_KEY", "a-value")]);
        let unreadable = std::sync::Arc::clone(&store.unreadable);
        let keynook = crate::Keynook {
            environment: environment.clone(),
            store: std::sync::Arc::new(store),
            store_name: "test store",
        };
        keynook
            .shared_keys()
            .save(&BTreeSet::from([name("A_KEY")]))
            .unwrap();
        let place = Place {
            environment: &environment,
            executable: "/tmp/keynook",
            zdotdir: None,
            login_shell: Some("/bin/zsh"),
        };
        let runner = crate::platform::command::ScriptedRunner::default();
        sync(&keynook, &place, &[], &runner);
        let startup = home.path().join(".zshrc");
        assert!(std::fs::read_to_string(&startup).unwrap().contains(BEGIN));

        unreadable.lock().unwrap().insert("A_KEY".into());
        let applied = sync(&keynook, &place, &[], &runner);
        assert_eq!(applied.problems.len(), 1);
        assert!(std::fs::read_to_string(&startup).unwrap().contains(BEGIN));
    }

    #[test]
    fn a_block_without_its_last_line_is_left_for_the_person() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".zshrc");
        let text = format!("{BEGIN}\nold line\nalias ll=ls\n");
        std::fs::write(&file, &text).unwrap();
        assert!(remove_block(&file).is_err());
        let error = write_block(&file, &format!("{BEGIN}\nnew\n{END}\n")).unwrap_err();
        assert!(error.to_string().contains(END), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn the_0x_clean_up_never_takes_the_block_for_its_own() {
        let text = block(
            Shell::Zsh,
            "keynook",
            Path::new("/c/session"),
            Path::new("/c/shells"),
        );
        assert!(!text.contains(crate::legacy::BEGIN));
        assert!(!text.contains(crate::legacy::END));
    }

    #[test]
    fn the_login_shells_file_is_made_and_others_only_when_there() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let files = startup_files(&environment, None, Some("/bin/zsh"));
        if !cfg!(windows) {
            assert_eq!(files, vec![(home.path().join(".zshrc"), Shell::Zsh)]);
        }
    }

    #[test]
    fn a_preview_runs_its_own_copy_with_its_own_prefix() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(
            |name| (name == "KEYNOOK_SERVICE_PREFIX").then(|| "keynook-demo".to_owned()),
            home.path().to_owned(),
        );
        let launcher = launcher(&environment, "/tmp/keynook");
        assert!(launcher.contains("KEYNOOK_SERVICE_PREFIX='keynook-demo'"));
        assert!(launcher.ends_with("'/tmp/keynook'"));
    }

    #[test]
    fn the_login_item_starts_this_program_by_its_full_path() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        assert_eq!(
            login_launcher(&environment, "/opt/homebrew/bin/keynook"),
            "'/opt/homebrew/bin/keynook'"
        );
        assert_eq!(
            launcher(&environment, "/opt/homebrew/bin/keynook"),
            "keynook"
        );
    }

    #[test]
    fn a_preview_never_follows_zdotdir_out_of_its_home() {
        let home = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().join(".zshrc");
        std::fs::write(&outside, "export EDITOR=vim\n").unwrap();
        let environment = KeynookEnvironment::new(
            |name| (name == "KEYNOOK_SERVICE_PREFIX").then(|| "keynook-test".to_owned()),
            home.path().to_owned(),
        );
        let zdotdir = elsewhere.path().to_string_lossy().into_owned();
        let place = Place {
            environment: &environment,
            executable: "/tmp/keynook",
            zdotdir: Some(&zdotdir),
            login_shell: Some("/bin/zsh"),
        };
        let values = [(name("A_KEY"), value("value"))];
        let runner = crate::platform::command::ScriptedRunner::default();
        apply(&place, &values, &[], &runner);
        assert_eq!(
            std::fs::read_to_string(&outside).unwrap(),
            "export EDITOR=vim\n"
        );
    }

    #[test]
    fn the_shared_list_survives_a_round_trip() {
        let folder = tempfile::tempdir().unwrap();
        let shared = SharedKeys::new(folder.path());
        assert!(shared.load().is_empty());
        shared
            .save(&BTreeSet::from([name("OPENAI_API_KEY")]))
            .unwrap();
        assert_eq!(shared.load(), BTreeSet::from([name("OPENAI_API_KEY")]));
    }
}
