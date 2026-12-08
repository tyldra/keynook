//! Keys shared with every program. New terminals read them through a marked block in the
//! shell's startup file, which asks Keynook for them; apps get them through the login session,
//! set when a key is shared and again at each login by a login item.
//!
//! Nothing is shared until the person shares a key, and the block and the login item exist
//! only while at least one key is shared. The block's markers differ from the 0.x block that
//! `legacy` removes, so updates never take it for a leftover.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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

/// The lines that set `values` in `shell`, each value quoted so the shell reads it as is.
pub fn exports(shell: Shell, values: &[(KeyName, SecretValue)]) -> String {
    let mut out = String::new();
    for (name, value) in values {
        let value = value.exposed();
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
        if let Err(error) = write_block(&file, &block(shell, &launcher)) {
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

/// The marked block for `shell`'s startup file.
pub fn block(shell: Shell, launcher: &str) -> String {
    let line = match shell {
        Shell::Zsh | Shell::Bash => {
            if launcher == "keynook" {
                format!(
                    "command -v keynook >/dev/null 2>&1 && eval \"$(keynook __shared {} 2>/dev/null)\"",
                    shell.name()
                )
            } else {
                format!(
                    "eval \"$({launcher} __shared {} 2>/dev/null)\"",
                    shell.name()
                )
            }
        }
        Shell::Fish => format!("{launcher} __shared fish 2>/dev/null | source"),
        Shell::PowerShell => format!(
            "if (Get-Command keynook -ErrorAction SilentlyContinue) {{ {launcher} __shared powershell | Out-String | Invoke-Expression }}"
        ),
    };
    format!("{BEGIN}\n{line}\n{END}\n")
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
    let without = strip_block(&current);
    let mut next = without.clone();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() && !next.ends_with("\n\n") {
        next.push('\n');
    }
    next.push_str(text);
    if is_own_file(file) {
        next = text.to_owned();
    }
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
    std::fs::write(file, strip_block(&current))?;
    Ok(true)
}

fn is_own_file(file: &Path) -> bool {
    file.file_name().is_some_and(|name| name == "keynook.fish")
}

/// `text` without the block, and without the blank line written before it.
fn strip_block(text: &str) -> String {
    let Some(start) = text.find(BEGIN) else {
        return text.to_owned();
    };
    let end = text[start..]
        .find(END)
        .map(|at| start + at + END.len())
        .unwrap_or(text.len());
    let end = if text[end..].starts_with('\n') {
        end + 1
    } else {
        end
    };
    let mut before = text[..start].to_owned();
    if before.ends_with("\n\n") {
        before.pop();
    }
    before + &text[end..]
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

/// Gives apps opened from now on these values, through the login session.
pub fn set_session(values: &[(KeyName, SecretValue)], runner: &dyn CommandRunner) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, value) in values {
        let result = if cfg!(target_os = "macos") {
            runner.run(
                "/bin/launchctl",
                &["setenv", name.as_str(), value.exposed()],
                None,
            )
        } else if cfg!(target_os = "linux") {
            runner.run(
                "systemctl",
                &[
                    "--user",
                    "set-environment",
                    &format!("{name}={}", value.exposed()),
                ],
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
pub fn unset_session(names: &[KeyName], runner: &dyn CommandRunner) {
    for name in names {
        if cfg!(target_os = "macos") {
            let _ = runner.run("/bin/launchctl", &["unsetenv", name.as_str()], None);
        } else if cfg!(target_os = "linux") {
            let _ = runner.run(
                "systemctl",
                &["--user", "unset-environment", name.as_str()],
                None,
            );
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
    let launcher = launcher(environment, place.executable);
    // A preview changes files only inside its stand-in home, wherever ZDOTDIR or
    // XDG_CONFIG_HOME point.
    let inside = |file: &Path| !preview || file.starts_with(&environment.home);
    if may_change_home {
        if values.is_empty() {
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
        } else {
            for (file, shell) in startup_files(environment, place.zdotdir, place.login_shell) {
                if !inside(&file) {
                    continue;
                }
                match write_block(&file, &block(shell, &launcher)) {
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
        unset_session(unshared, runner);
        applied.problems.extend(set_session(values, runner));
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
            exports(Shell::Zsh, &values),
            "export A_KEY='it'\\''s $HOME \\ \"x\"'\n"
        );
        assert_eq!(
            exports(Shell::Fish, &values),
            "set -gx A_KEY 'it\\'s $HOME \\\\ \"x\"'\n"
        );
        assert_eq!(
            exports(Shell::PowerShell, &values),
            "$env:A_KEY = 'it''s $HOME \\ \"x\"'\n"
        );
    }

    #[test]
    fn the_block_goes_in_once_and_comes_out_leaving_the_rest() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".zshrc");
        std::fs::write(&file, "export EDITOR=vim\nalias ll=ls\n").unwrap();
        let text = block(Shell::Zsh, "keynook");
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

    #[test]
    fn the_0x_clean_up_never_takes_the_block_for_its_own() {
        let text = block(Shell::Zsh, "keynook");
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
