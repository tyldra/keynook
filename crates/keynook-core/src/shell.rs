use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{KeynookError, Result};
use crate::private_files::make_private_directory;
use crate::quoting::shell_quoted;

/// The shells `keynook init` supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shell {
    Zsh,
    Bash,
    /// PowerShell 7 (`pwsh`) and Windows PowerShell, on every system.
    PowerShell,
}

impl Shell {
    pub const ALL: [Shell; 3] = [Shell::Zsh, Shell::Bash, Shell::PowerShell];

    pub fn raw(self) -> &'static str {
        match self {
            Self::Zsh => "zsh",
            Self::Bash => "bash",
            Self::PowerShell => "powershell",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> {
        match raw {
            "zsh" => Some(Self::Zsh),
            "bash" => Some(Self::Bash),
            "powershell" | "pwsh" => Some(Self::PowerShell),
            _ => None,
        }
    }

    /// The script the shell runs at startup. It sets the keys whose scope reaches shells, in
    /// zsh just before the first command so a new terminal opens as fast as before, and again
    /// after a `keynook` command that changes keys, because a separate process can't change
    /// the shell that started it. Entering or leaving a folder with a `.keynook` file loads
    /// them again with that project's names, and so does a change made in another terminal.
    pub fn integration(self, executable: &str) -> String {
        match self {
            Self::Zsh => {
                include_str!("shell/zsh.in").replace("{executable}", &shell_quoted(executable))
            }
            Self::Bash => {
                include_str!("shell/bash.in").replace("{executable}", &shell_quoted(executable))
            }
            Self::PowerShell => include_str!("shell/powershell.ps1")
                .replace("{executable}", &powershell_quoted(executable)),
        }
    }

    /// The line people add to their startup file by hand, as the docs show it.
    pub fn documented_line(self) -> &'static str {
        match self {
            Self::Zsh => "eval \"$(keynook init zsh)\"",
            Self::Bash => "eval \"$(keynook init bash)\"",
            Self::PowerShell => "keynook init powershell | Out-String | Invoke-Expression",
        }
    }

    fn script_name(self) -> &'static str {
        match self {
            Self::Zsh => "shell.zsh",
            Self::Bash => "shell.bash",
            Self::PowerShell => "shell.ps1",
        }
    }
}

/// Quotes a word for PowerShell: single quotes, with each `'` doubled.
pub fn powershell_quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "''"))
}

pub const BEGIN: &str = "# >>> keynook >>>";
pub const END: &str = "# <<< keynook <<<";

/// Connects a shell to Keynook. Keynook's shell code lives in its own file in the config folder
/// (`shell.zsh`, `shell.bash` or `shell.ps1`), which Keynook rewrites when it changes; the
/// shell's startup file only gets a marked line that loads it, and only while that file exists.
/// Uninstalling removes the line and the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellSetup {
    pub shell: Shell,
    /// The startup file.
    pub file: PathBuf,
    /// Keynook's own shell code.
    pub script: PathBuf,
    /// The home folder, to show and write paths as ~/….
    pub home: PathBuf,
}

/// Where each shell's startup file is, as this system's terminals run them.
#[derive(Debug, Clone, Default)]
pub struct StartupFiles {
    pub zdotdir: Option<String>,
    /// `$PROFILE` as PowerShell reports it, when known.
    pub powershell_profile: Option<PathBuf>,
}

impl ShellSetup {
    /// Every shell Keynook supports, for this user.
    pub fn all(home: &Path, config_directory: &Path, files: &StartupFiles) -> Vec<Self> {
        let zsh_home = files
            .zdotdir
            .as_deref()
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.to_owned());
        // macOS terminals start login shells, which read ~/.bash_profile; Linux terminals
        // start interactive ones, which read ~/.bashrc.
        let bash_file = if cfg!(target_os = "macos") {
            ".bash_profile"
        } else {
            ".bashrc"
        };
        let powershell = files
            .powershell_profile
            .clone()
            .unwrap_or_else(|| default_powershell_profile(home));
        [
            (Shell::Zsh, zsh_home.join(".zshrc")),
            (Shell::Bash, home.join(bash_file)),
            (Shell::PowerShell, powershell),
        ]
        .into_iter()
        .map(|(shell, file)| Self {
            shell,
            file,
            script: config_directory.join(shell.script_name()),
            home: home.to_owned(),
        })
        .collect()
    }

    /// The one for the user's shell: PowerShell on Windows, bash when `SHELL` says so, zsh
    /// otherwise.
    pub fn preferred(
        home: &Path,
        config_directory: &Path,
        files: &StartupFiles,
        shell_variable: Option<&str>,
    ) -> Self {
        let all = Self::all(home, config_directory, files);
        let index = if cfg!(windows) {
            2
        } else if shell_variable.is_some_and(|s| s.ends_with("/bash")) {
            1
        } else if shell_variable.is_some_and(|s| s.ends_with("/pwsh")) {
            2
        } else {
            0
        };
        all[index].clone()
    }

    /// A path under the home folder as ~/…, which shells expand; any other path as it is.
    pub fn display(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) if !rest.as_os_str().is_empty() => {
                format!("~/{}", rest.to_string_lossy().replace('\\', "/"))
            }
            _ => path.display().to_string(),
        }
    }

    /// The marked lines for the startup file.
    pub fn block(&self) -> String {
        let line = match self.shell {
            Shell::PowerShell => {
                let path = powershell_quoted(&self.script.display().to_string());
                format!("if (Test-Path -LiteralPath {path}) {{ . {path} }}")
            }
            Shell::Zsh | Shell::Bash => {
                let shown = self.display(&self.script);
                // Plain paths stay readable in someone's startup file; anything else is quoted.
                let safe = shown
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-./~".contains(c));
                let quoted = if safe {
                    shown
                } else if let Some(rest) = shown.strip_prefix("~/") {
                    format!("~/{}", shell_quoted(rest))
                } else {
                    shell_quoted(&shown)
                };
                format!("[ -r {quoted} ] && source {quoted}")
            }
        };
        format!("{BEGIN}\n{line}\n{END}\n")
    }

    /// The first line of Keynook's shell file, naming the version that wrote it.
    pub fn header(version: &str, shell: Shell) -> String {
        format!(
            "# Keynook {version} for {}. Keynook rewrites this file; edits here are lost.",
            shell.raw()
        )
    }

    fn text(&self) -> String {
        fs::read_to_string(self.target()).unwrap_or_default()
    }

    /// The startup file itself, through a symlink: dotfiles managers keep it elsewhere.
    fn target(&self) -> PathBuf {
        fs::canonicalize(&self.file).unwrap_or_else(|_| self.file.clone())
    }

    /// Whether the startup file loads Keynook: Keynook's line, or one someone wrote by hand.
    pub fn is_installed(&self) -> bool {
        let text = self.text();
        text.contains(BEGIN) || !hand_written_lines(&text).is_empty()
    }

    /// Writes Keynook's shell file and adds the marked line at the end of the startup file,
    /// unless it loads Keynook already.
    pub fn install(&self, executable: &str, version: &str) -> Result<()> {
        self.write_script(executable, version)?;
        if self.is_installed() {
            return Ok(());
        }
        let mut text = self.text();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&self.block());
        self.write_startup(&text)
    }

    /// Rewrites Keynook's shell file when another version wrote it, so an upgrade reaches new
    /// terminals without touching the startup file. Does nothing when the file isn't there.
    pub fn refresh(&self, executable: &str, version: &str) {
        let Ok(existing) = fs::read_to_string(&self.script) else {
            return;
        };
        if existing.lines().next() != Some(Self::header(version, self.shell).as_str()) {
            let _ = self.write_script(executable, version);
        }
    }

    /// Removes Keynook's line, the line Keynook's docs once asked people to add, and Keynook's
    /// shell file. Returns whether the startup file changed; a hand-written line of another
    /// shape stays, and `hand_written_lines` finds it.
    pub fn uninstall(&self) -> Result<bool> {
        let _ = fs::remove_file(&self.script);
        let text = self.text();
        let mut lines: Vec<&str> = text.split('\n').collect();
        let mut removed = false;
        if let Some(start) = lines.iter().position(|l| *l == BEGIN)
            && let Some(offset) = lines[start..].iter().position(|l| *l == END)
        {
            lines.drain(start..=start + offset);
            // The blank line install put before the block.
            if start > 0
                && lines[start - 1].is_empty()
                && (start == lines.len() || lines[start].is_empty())
            {
                lines.remove(start - 1);
            }
            removed = true;
        }
        let before = lines.len();
        lines.retain(|l| l.trim() != self.shell.documented_line());
        removed |= lines.len() != before;
        if !removed {
            return Ok(false);
        }
        self.write_startup(&lines.join("\n"))?;
        Ok(true)
    }

    fn write_script(&self, executable: &str, version: &str) -> Result<()> {
        let directory = self.script.parent().unwrap_or(Path::new("."));
        make_private_directory(directory).map_err(|e| self.failure(&self.script, &e))?;
        let text = format!(
            "{}\n{}",
            Self::header(version, self.shell),
            self.shell.integration(executable)
        );
        fs::write(&self.script, text).map_err(|e| self.failure(&self.script, &e))
    }

    /// Writes the startup file through a symlink, keeping its permissions.
    fn write_startup(&self, text: &str) -> Result<()> {
        let target = self.target();
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| self.failure(&self.file, &e))?;
        }
        let permissions = fs::metadata(&target).ok().map(|m| m.permissions());
        let temporary = target.with_extension(format!("keynook-{}", std::process::id()));
        fs::write(&temporary, text).map_err(|e| self.failure(&self.file, &e))?;
        if let Some(permissions) = permissions {
            let _ = fs::set_permissions(&temporary, permissions);
        }
        fs::rename(&temporary, &target).map_err(|e| {
            let _ = fs::remove_file(&temporary);
            self.failure(&self.file, &e)
        })
    }

    fn failure(&self, path: &Path, error: &std::io::Error) -> KeynookError {
        KeynookError::new(format!("Couldn't change {}: {error}", self.display(path)))
    }
}

/// PowerShell's `$PROFILE` when PowerShell can't be asked.
fn default_powershell_profile(home: &Path) -> PathBuf {
    if cfg!(windows) {
        home.join("Documents")
            .join("PowerShell")
            .join("Microsoft.PowerShell_profile.ps1")
    } else {
        home.join(".config")
            .join("powershell")
            .join("Microsoft.PowerShell_profile.ps1")
    }
}

/// Lines outside Keynook's block that load keynook's shell code.
pub fn hand_written_lines(text: &str) -> Vec<String> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.split('\n') {
        if line == BEGIN {
            inside = true;
        }
        let trimmed = line.trim();
        if !inside
            && !trimmed.starts_with('#')
            && trimmed.contains("keynook")
            && trimmed.contains(" init ")
        {
            found.push(line.to_owned());
        }
        if line == END {
            inside = false;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setups(home: &Path) -> Vec<ShellSetup> {
        ShellSetup::all(
            home,
            &home.join(".config/keynook"),
            &StartupFiles::default(),
        )
    }

    #[test]
    fn install_adds_one_marked_line_and_uninstall_takes_it_back() {
        let home = tempfile::tempdir().unwrap();
        let zsh = &setups(home.path())[0];
        fs::write(&zsh.file, "export EDITOR=vim").unwrap();
        zsh.install("/opt/keynook", "1.0.0").unwrap();
        let text = fs::read_to_string(&zsh.file).unwrap();
        assert_eq!(
            text,
            "export EDITOR=vim\n\n# >>> keynook >>>\n[ -r ~/.config/keynook/shell.zsh ] && source ~/.config/keynook/shell.zsh\n# <<< keynook <<<\n"
        );
        assert!(zsh.is_installed());
        let script = fs::read_to_string(&zsh.script).unwrap();
        assert!(
            script.starts_with("# Keynook 1.0.0 for zsh.")
                && script.contains("_keynook_bin='/opt/keynook'")
        );
        zsh.install("/opt/keynook", "1.0.0").unwrap();
        assert_eq!(fs::read_to_string(&zsh.file).unwrap(), text);
        assert!(zsh.uninstall().unwrap());
        assert_eq!(
            fs::read_to_string(&zsh.file).unwrap(),
            "export EDITOR=vim\n"
        );
        assert!(!zsh.script.exists());
    }

    #[test]
    fn a_hand_written_line_counts_and_the_documented_one_is_removed() {
        let home = tempfile::tempdir().unwrap();
        let bash = &setups(home.path())[1];
        fs::write(
            &bash.file,
            "eval \"$(keynook init bash)\"\nalias ll='ls -l'\n",
        )
        .unwrap();
        assert!(bash.is_installed());
        assert!(bash.uninstall().unwrap());
        assert_eq!(
            fs::read_to_string(&bash.file).unwrap(),
            "alias ll='ls -l'\n"
        );
        assert!(!bash.is_installed());
    }

    #[test]
    fn refresh_rewrites_only_another_versions_script() {
        let home = tempfile::tempdir().unwrap();
        let zsh = &setups(home.path())[0];
        zsh.refresh("/opt/keynook", "2.0.0");
        assert!(!zsh.script.exists());
        zsh.install("/opt/keynook", "1.0.0").unwrap();
        zsh.refresh("/new/keynook", "2.0.0");
        let script = fs::read_to_string(&zsh.script).unwrap();
        assert!(script.starts_with("# Keynook 2.0.0") && script.contains("/new/keynook"));
    }

    #[test]
    fn powershell_loads_its_script_by_full_path() {
        let home = tempfile::tempdir().unwrap();
        let powershell = &setups(home.path())[2];
        assert!(powershell.block().contains("if (Test-Path -LiteralPath '"));
        assert_eq!(powershell_quoted("it's"), "'it''s'");
        assert!(
            Shell::PowerShell
                .integration("C:\\K's\\keynook.exe")
                .contains("$global:_keynook_bin = 'C:\\K''s\\keynook.exe'")
        );
    }

    #[cfg(unix)]
    #[test]
    fn writes_through_a_symlinked_startup_file() {
        let home = tempfile::tempdir().unwrap();
        let dotfiles = home.path().join("dotfiles");
        fs::create_dir(&dotfiles).unwrap();
        fs::write(dotfiles.join("zshrc"), "# mine\n").unwrap();
        std::os::unix::fs::symlink(dotfiles.join("zshrc"), home.path().join(".zshrc")).unwrap();
        setups(home.path())[0]
            .install("/opt/keynook", "1.0.0")
            .unwrap();
        assert!(
            fs::symlink_metadata(home.path().join(".zshrc"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            fs::read_to_string(dotfiles.join("zshrc"))
                .unwrap()
                .contains(BEGIN)
        );
    }
}
