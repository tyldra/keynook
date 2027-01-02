//! Moving from Keynook 0.x, which gave keys to every shell and app.
//!
//! 0.x kept values under the same item names, so keys need nothing. What it set up around
//! them goes: the marked block in shell startup files, the login item, the values it put in
//! the login session, and its own files. Projects it was allowed to load become project
//! entries, with the profile they used turned into bindings.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::KeyName;
use crate::error::Result;
use crate::needs::keynook_file_names;
use crate::paths::KeynookEnvironment;
use crate::platform::command::CommandRunner;
use crate::private_files::write_private;
use crate::project::{Project, ProjectBook};
use crate::settings::SettingsFile;

pub const BEGIN: &str = "# >>> keynook >>>";
pub const END: &str = "# <<< keynook <<<";

/// Something an older version created that this one no longer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retired {
    /// A file in Keynook's folder.
    ConfigFile(&'static str),
    /// The marked block in shell startup files.
    ShellBlock,
    /// The login item (LaunchAgent and its log, autostart entry, scheduled task).
    LoginItem,
    /// Values given to apps through the login session.
    SessionValues,
}

/// One retired item and the version that stopped using it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetiredItem {
    pub dropped_in: &'static str,
    pub item: Retired,
}

const fn dropped(dropped_in: &'static str, item: Retired) -> RetiredItem {
    RetiredItem { dropped_in, item }
}

/// Everything any version created that this one no longer uses. Add an entry in the change
/// that stops using something; updates and uninstall both remove what is listed.
pub const RETIRED: &[RetiredItem] = &[
    dropped("1.0.0", Retired::ShellBlock),
    dropped("1.0.0", Retired::LoginItem),
    dropped("1.0.0", Retired::SessionValues),
    dropped("1.0.0", Retired::ConfigFile("keys")),
    dropped("1.0.0", Retired::ConfigFile(".keys.lock")),
    dropped("1.0.0", Retired::ConfigFile("profiles.json")),
    dropped("1.0.0", Retired::ConfigFile(".profiles.json.lock")),
    dropped("1.0.0", Retired::ConfigFile("projects.json")),
    dropped("1.0.0", Retired::ConfigFile("apps-profile.json")),
    dropped("1.0.0", Retired::ConfigFile("changed")),
    dropped("1.0.0", Retired::ConfigFile("preferences.json")),
    dropped("1.0.0", Retired::ConfigFile("shell.zsh")),
    dropped("1.0.0", Retired::ConfigFile("shell.bash")),
    dropped("1.0.0", Retired::ConfigFile("shell.ps1")),
    dropped("1.0.0", Retired::ConfigFile("access.log")),
    dropped("1.0.0", Retired::ConfigFile("access.log.1")),
    dropped("2.0.0", Retired::ConfigFile("grants.json")),
];

/// What 0.x left on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leftovers {
    /// Startup files with the marked block.
    pub startup_files: Vec<PathBuf>,
    /// The login item's files (plist and log, or autostart entry).
    pub login_item: Vec<PathBuf>,
    /// Names 0.x may have put in the login session.
    pub session_names: Vec<KeyName>,
    /// Old files in Keynook's folder.
    pub files: Vec<PathBuf>,
    /// Allowed project folders and the profile each used.
    pub projects: Vec<(PathBuf, Option<String>)>,
}

impl Leftovers {
    pub fn is_empty(&self) -> bool {
        self.startup_files.is_empty()
            && self.login_item.is_empty()
            && self.files.is_empty()
            && self.projects.is_empty()
    }

    /// One line per thing that goes, for people to read before it does.
    pub fn summary(&self, environment: &KeynookEnvironment) -> Vec<String> {
        let mut lines = Vec::new();
        for file in &self.startup_files {
            lines.push(format!(
                "the keynook block in {}",
                environment.display(file)
            ));
        }
        for file in &self.login_item {
            lines.push(environment.display(file));
        }
        if !self.session_names.is_empty() {
            lines.push(format!(
                "{} values 0.x gave to apps through the login session",
                self.session_names.len()
            ));
        }
        if !self.projects.is_empty() {
            lines.push(format!(
                "{} allowed projects, kept as project settings",
                self.projects.len()
            ));
        }
        if !self.files.is_empty() {
            lines.push(format!(
                "{} old files in {}",
                self.files.len(),
                environment.display(&environment.config_directory)
            ));
        }
        lines
    }
}

#[derive(Deserialize)]
struct TrustRecord {
    profile: Option<String>,
}

#[derive(Deserialize, Default)]
struct OldBook {
    #[serde(default)]
    keys: Vec<OldMember>,
}

#[derive(Deserialize)]
struct OldMember {
    key: String,
    fills: String,
    profile: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct OldPreferences {
    clipboard_seconds: Option<u32>,
    profile: Option<String>,
}

/// The startup files 0.x may have written its block to.
pub fn startup_files(environment: &KeynookEnvironment, zdotdir: Option<&str>) -> Vec<PathBuf> {
    let home = &environment.home;
    let zsh = zdotdir
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone());
    vec![
        zsh.join(".zshrc"),
        home.join(".bash_profile"),
        home.join(".bashrc"),
        home.join("Documents/PowerShell/Microsoft.PowerShell_profile.ps1"),
        home.join("Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1"),
        environment
            .config_home()
            .join("powershell/Microsoft.PowerShell_profile.ps1"),
    ]
}

/// The login item's files 0.x installed.
pub fn login_item_files(environment: &KeynookEnvironment) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![
            environment
                .home
                .join("Library/LaunchAgents/keynook.publish.plist"),
            environment.home.join("Library/Logs/keynook.log"),
        ]
    } else if cfg!(target_os = "linux") {
        vec![
            environment
                .config_home()
                .join("autostart/keynook-publish.desktop"),
        ]
    } else {
        Vec::new()
    }
}

/// Looks for what 0.x left. A preview copy (its own prefix) has no shell block or login item.
pub fn find(environment: &KeynookEnvironment, zdotdir: Option<&str>) -> Leftovers {
    let folder = &environment.config_directory;
    let mut leftovers = Leftovers::default();
    for retired in RETIRED {
        match retired.item {
            // A preview copy (its own prefix) never set these up.
            Retired::ShellBlock if !environment.is_preview() => {
                leftovers.startup_files = startup_files(environment, zdotdir)
                    .into_iter()
                    .filter(|file| {
                        std::fs::read_to_string(file).is_ok_and(|text| text.contains(BEGIN))
                    })
                    .collect();
            }
            Retired::LoginItem if !environment.is_preview() => {
                leftovers.login_item = login_item_files(environment)
                    .into_iter()
                    .filter(|file| file.exists())
                    .collect();
            }
            Retired::SessionValues if !environment.is_preview() => {
                if let Ok(text) = std::fs::read_to_string(folder.join("keys")) {
                    leftovers.session_names = text
                        .lines()
                        .filter_map(|line| line.split_whitespace().next())
                        .filter_map(|name| KeyName::new(name).ok())
                        .collect();
                }
            }
            Retired::ConfigFile(name) => {
                let file = folder.join(name);
                if file.exists() {
                    leftovers.files.push(file);
                }
            }
            _ => {}
        }
    }
    let records: BTreeMap<String, TrustRecord> = std::fs::read(folder.join("projects.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    leftovers.projects = records
        .into_iter()
        .filter_map(|(file, record)| {
            let file = PathBuf::from(file);
            Some((file.parent()?.to_owned(), record.profile))
        })
        .collect();
    leftovers
}

/// What moving did, and what didn't work.
#[derive(Debug, Default)]
pub struct Moved {
    pub done: Vec<String>,
    pub problems: Vec<String>,
}

/// Moves everything `leftovers` lists. Each step goes on when one fails, and finding
/// nothing left makes running it again do nothing.
pub fn migrate(
    environment: &KeynookEnvironment,
    leftovers: &Leftovers,
    stored: &BTreeSet<KeyName>,
    runner: &dyn CommandRunner,
) -> Moved {
    let mut moved = Moved::default();
    let folder = &environment.config_directory;

    // Projects and their profile, before the files that describe them go.
    let book: OldBook = std::fs::read(folder.join("profiles.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    let preferences: OldPreferences = std::fs::read(folder.join("preferences.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    let projects = ProjectBook::new(folder);
    let mut not_moved: BTreeSet<&Path> = BTreeSet::new();
    for (root, chosen) in &leftovers.projects {
        let text = std::fs::read_to_string(root.join(".keynook")).unwrap_or_default();
        let profile = chosen
            .clone()
            .or_else(|| preferences.profile.clone())
            .or_else(|| first_profile(&text));
        let project = Project::find(root);
        match bind_profile(
            &projects,
            &project,
            &text,
            profile.as_deref(),
            &book,
            stored,
        ) {
            Ok(()) => moved
                .done
                .push(format!("Kept the project at {}", environment.display(root))),
            Err(error) => {
                not_moved.insert(root);
                moved.problems.push(error.message);
            }
        }
    }
    let mut settings_moved = true;
    if let Some(seconds) = preferences.clipboard_seconds {
        let file = SettingsFile::new(folder);
        let mut settings = file.load();
        settings.clipboard_seconds = seconds.clamp(5, 600);
        if let Err(error) = file.save(&settings) {
            settings_moved = false;
            moved.problems.push(error.message);
        }
    }

    // What didn't move is read from these again the next time. What did is taken out of them,
    // so the next time doesn't undo what the person changed since.
    let mut still_needed: Vec<&str> = Vec::new();
    if !not_moved.is_empty() {
        still_needed.extend(["projects.json", "profiles.json", "preferences.json"]);
        let kept = keep_entries(&folder.join("projects.json"), |file| {
            Path::new(file)
                .parent()
                .is_some_and(|root| not_moved.contains(root))
        });
        if let Err(error) = kept {
            moved
                .problems
                .push(format!("Couldn't update projects.json: {error}"));
        }
        if settings_moved && preferences.clipboard_seconds.is_some() {
            let kept = keep_entries(&folder.join("preferences.json"), |name| {
                name != "clipboardSeconds"
            });
            if let Err(error) = kept {
                moved
                    .problems
                    .push(format!("Couldn't update preferences.json: {error}"));
            }
        }
    } else if !settings_moved {
        still_needed.push("preferences.json");
    }

    for file in &leftovers.startup_files {
        match remove_block(file) {
            Ok(()) => moved.done.push(format!(
                "Removed the keynook block from {}",
                environment.display(file)
            )),
            Err(error) => moved.problems.push(format!(
                "Couldn't edit {}: {error}",
                environment.display(file)
            )),
        }
    }
    remove_login_item(environment, leftovers, runner, &mut moved);
    unset_session(&leftovers.session_names, runner, &mut moved);
    for file in &leftovers.files {
        if still_needed.iter().any(|name| file.ends_with(name)) {
            continue;
        }
        if let Err(error) = std::fs::remove_file(file)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            moved.problems.push(format!(
                "Couldn't delete {}: {error}",
                environment.display(file)
            ));
        }
    }
    moved
}

/// Leaves only the entries of the JSON object in `file` whose names `is_kept` takes.
fn keep_entries(file: &Path, is_kept: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let mut entries: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&std::fs::read(file)?)?;
    entries.retain(|name, _| is_kept(name));
    write_private(file, &serde_json::to_vec_pretty(&entries)?)
}

fn first_profile(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.split('#').next()?.trim();
        line.strip_prefix('[')?
            .strip_suffix(']')
            .map(|p| p.trim().to_owned())
    })
}

/// Turns a 0.x project's profile into bindings: under `prod`, a key put in prod that fills
/// `NAME`, a `NAME = KEY` line under `[prod]`, or else a stored key named `NAME_PROD`.
fn bind_profile(
    projects: &ProjectBook,
    project: &Project,
    text: &str,
    profile: Option<&str>,
    book: &OldBook,
    stored: &BTreeSet<KeyName>,
) -> Result<()> {
    let mut entry = projects.load(project)?;
    let Some(profile) = profile else {
        return projects.save(project, &entry);
    };
    let mut section: Option<String> = None;
    let mut explicit: BTreeMap<KeyName, KeyName> = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Some(name.trim().to_owned());
            continue;
        }
        if section.as_deref() == Some(profile)
            && let Some((left, right)) = line.split_once('=')
            && let (Ok(name), Ok(key)) = (KeyName::new(left.trim()), KeyName::new(right.trim()))
        {
            explicit.insert(name, key);
        }
    }
    let suffix = format!("_{}", profile.to_uppercase());
    let names: BTreeSet<KeyName> = keynook_file_names(text).into_iter().collect();
    for name in names {
        let member = book
            .keys
            .iter()
            .find(|m| m.profile == profile && m.fills == name.as_str())
            .and_then(|m| KeyName::new(&m.key).ok());
        let key = explicit.get(&name).cloned().or(member).or_else(|| {
            KeyName::new(&format!("{name}{suffix}"))
                .ok()
                .filter(|key| stored.contains(key))
        });
        if let Some(key) = key
            && key != name
        {
            entry.bindings.insert(name, key);
        }
    }
    projects.save(project, &entry)
}

/// Deletes the lines from BEGIN to END, keeping the rest of the file as it was. An error when
/// END is gone: what follows BEGIN may be the person's own.
pub fn remove_block(file: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(file)?;
    let mut kept = Vec::new();
    let mut inside = false;
    for line in text.split('\n') {
        if line.trim_end() == BEGIN {
            inside = true;
            continue;
        }
        if inside {
            if line.trim_end() == END {
                inside = false;
            }
            continue;
        }
        kept.push(line);
    }
    if inside {
        return Err(crate::shared::unclosed(END));
    }
    std::fs::write(file, kept.join("\n"))
}

fn remove_login_item(
    environment: &KeynookEnvironment,
    leftovers: &Leftovers,
    runner: &dyn CommandRunner,
    moved: &mut Moved,
) {
    if cfg!(target_os = "macos") && !leftovers.login_item.is_empty() {
        let uid = runner
            .run("/usr/bin/id", &["-u"], None)
            .map(|r| r.stdout_text().trim().to_owned())
            .unwrap_or_default();
        // Fails harmlessly when it isn't loaded.
        let _ = runner.run(
            "/bin/launchctl",
            &["bootout", &format!("gui/{uid}/keynook.publish")],
            None,
        );
    }
    if cfg!(windows) && !environment.is_preview() {
        let _ = runner.run(
            "schtasks",
            &["/Delete", "/TN", "Keynook\\Publish", "/F"],
            None,
        );
    }
    for file in &leftovers.login_item {
        match std::fs::remove_file(file) {
            Ok(()) => moved
                .done
                .push(format!("Removed {}", environment.display(file))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => moved.problems.push(format!(
                "Couldn't delete {}: {error}",
                environment.display(file)
            )),
        }
    }
}

fn unset_session(names: &[KeyName], runner: &dyn CommandRunner, moved: &mut Moved) {
    if names.is_empty() {
        return;
    }
    if cfg!(target_os = "macos") {
        for name in names {
            let _ = runner.run("/bin/launchctl", &["unsetenv", name.as_str()], None);
        }
    } else if cfg!(target_os = "linux") {
        let mut arguments = vec!["--user", "unset-environment"];
        arguments.extend(names.iter().map(KeyName::as_str));
        let _ = runner.run("systemctl", &arguments, None);
    }
    moved.done.push("Took the keys back out of the login session; apps already open keep theirs until they restart".into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::command::ScriptedRunner;

    fn environment(home: &Path) -> KeynookEnvironment {
        KeynookEnvironment::new(|_| None, home.to_owned())
    }

    #[test]
    fn a_0x_block_without_its_last_line_is_left_for_the_person() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".zshrc");
        let text = format!("{BEGIN}\nold line\nalias ll=ls\n");
        std::fs::write(&file, &text).unwrap();
        assert!(remove_block(&file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn a_project_that_didnt_move_is_moved_the_next_time() {
        let home = tempfile::tempdir().unwrap();
        let environment = environment(home.path());
        let folder = &environment.config_directory;
        std::fs::create_dir_all(folder).unwrap();
        let root = home.path().join("app");
        std::fs::create_dir_all(&root).unwrap();
        // A choice to save: an entry that holds nothing has no file, on any system.
        std::fs::write(root.join(".keynook"), "A_KEY\n[prod]\nA_KEY = A_WORK\n").unwrap();
        std::fs::write(
            folder.join("projects.json"),
            serde_json::json!({
                root.join(".keynook").display().to_string(): {"profile": "prod"}
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(folder.join("shell.zsh"), "x").unwrap();
        // A file where the projects' folder goes: no entry can be saved.
        std::fs::write(folder.join("projects"), "").unwrap();
        let migrate = || {
            let leftovers = find(&environment, None);
            migrate(
                &environment,
                &leftovers,
                &BTreeSet::new(),
                &ScriptedRunner::default(),
            )
        };
        assert!(!migrate().problems.is_empty());
        assert!(folder.join("projects.json").exists());
        assert!(!folder.join("shell.zsh").exists(), "the rest still goes");

        std::fs::remove_file(folder.join("projects")).unwrap();
        let moved = migrate();
        assert!(moved.problems.is_empty(), "{:?}", moved.problems);
        assert!(!folder.join("projects.json").exists());
    }

    #[test]
    fn trying_again_for_one_project_leaves_what_moved_before_alone() {
        let home = tempfile::tempdir().unwrap();
        let environment = environment(home.path());
        let folder = &environment.config_directory;
        let projects = ProjectBook::new(folder);
        let mut old = serde_json::Map::new();
        let roots = ["moves", "fails"].map(|name| home.path().join(name));
        for root in &roots {
            std::fs::create_dir_all(root).unwrap();
            std::fs::write(root.join(".keynook"), "A_KEY\n[prod]\nA_KEY = A_WORK\n").unwrap();
            old.insert(
                root.join(".keynook").display().to_string(),
                serde_json::json!({"profile": "prod"}),
            );
        }
        let [moves, fails] = roots.map(|root| Project::find(&root));
        // An entry that can't be read stops its project, and only that one.
        let mut entry = projects.load(&fails).unwrap();
        let name = |name: &str| KeyName::new(name).unwrap();
        entry.bindings.insert(name("A_KEY"), name("B_KEY"));
        projects.save(&fails, &entry).unwrap();
        let (damaged, _) = projects.all().remove(0);
        std::fs::write(damaged, "{").unwrap();
        std::fs::write(
            folder.join("projects.json"),
            serde_json::Value::Object(old).to_string(),
        )
        .unwrap();
        std::fs::write(
            folder.join("preferences.json"),
            r#"{"clipboardSeconds": 90, "profile": "prod"}"#,
        )
        .unwrap();
        let migrate = || {
            migrate(
                &environment,
                &find(&environment, None),
                &BTreeSet::new(),
                &ScriptedRunner::default(),
            )
        };
        assert_eq!(migrate().problems.len(), 1);
        let settings = SettingsFile::new(folder);
        assert_eq!(settings.load().clipboard_seconds, 90);

        let mut entry = projects.load(&moves).unwrap();
        assert_eq!(entry.bindings[&name("A_KEY")], name("A_WORK"));
        entry.bindings.insert(name("A_KEY"), name("A_HOME"));
        projects.save(&moves, &entry).unwrap();
        let mut chosen = settings.load();
        chosen.clipboard_seconds = 30;
        settings.save(&chosen).unwrap();

        assert_eq!(migrate().problems.len(), 1);
        let entry = projects.load(&moves).unwrap();
        assert_eq!(entry.bindings[&name("A_KEY")], name("A_HOME"));
        assert_eq!(settings.load().clipboard_seconds, 30);
        assert!(folder.join("projects.json").exists());
    }

    #[test]
    fn moves_a_0x_setup_and_keeps_the_rest_of_the_startup_file() {
        let home = tempfile::tempdir().unwrap();
        let environment = environment(home.path());
        let folder = &environment.config_directory;
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(
            home.path().join(".zshrc"),
            "export EDITOR=vim\n# >>> keynook >>>\n[ -r ~/.config/keynook/shell.zsh ] && source ~/.config/keynook/shell.zsh\n# <<< keynook <<<\nalias ll=ls\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("keys"),
            "OPENAI_API_KEY\nDB_URL shells\nDB_URL_PROD\n",
        )
        .unwrap();
        std::fs::write(folder.join("shell.zsh"), "x").unwrap();
        let project = home.path().join("app");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join(".keynook"),
            "OPENAI_API_KEY\nDB_URL\n[dev]\n[prod]\nOPENAI_API_KEY = OPENAI_WORK\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("projects.json"),
            // Built by serde, as 0.x wrote it: a Windows path has backslashes to escape.
            serde_json::json!({
                project.join(".keynook").display().to_string(): {"digest": "x", "profile": "prod"}
            })
            .to_string(),
        )
        .unwrap();

        let leftovers = find(&environment, None);
        assert_eq!(leftovers.startup_files, vec![home.path().join(".zshrc")]);
        assert_eq!(leftovers.session_names.len(), 3);
        assert_eq!(
            leftovers.projects,
            vec![(project.clone(), Some("prod".into()))]
        );

        let runner = ScriptedRunner::default();
        let stored: BTreeSet<KeyName> = [KeyName::new("DB_URL_PROD").unwrap()].into();
        let moved = migrate(&environment, &leftovers, &stored, &runner);
        assert!(moved.problems.is_empty(), "{:?}", moved.problems);
        assert_eq!(
            std::fs::read_to_string(home.path().join(".zshrc")).unwrap(),
            "export EDITOR=vim\nalias ll=ls\n"
        );
        assert!(!folder.join("keys").exists() && !folder.join("shell.zsh").exists());
        let entry = ProjectBook::new(folder)
            .load(&Project::find(&project))
            .unwrap();
        let bindings: Vec<(&str, &str)> = entry
            .bindings
            .iter()
            .map(|(name, key)| (name.as_str(), key.as_str()))
            .collect();
        assert_eq!(
            bindings,
            vec![("DB_URL", "DB_URL_PROD"), ("OPENAI_API_KEY", "OPENAI_WORK")]
        );
        assert!(
            find(&environment, None).is_empty(),
            "nothing left the second time"
        );
    }
}
