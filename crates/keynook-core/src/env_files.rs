//! Profiles as .env files. While a project has them on (`keynook env-file on`), Keynook's
//! background server (`keynook __serve`) keeps a named pipe at the project's `.env` and at
//! `.env.<profile>` for each profile, and answers each read with the values. Tools that read
//! those files themselves (Next.js, Vite, `node --env-file`, dotenv, Docker Compose) get the
//! right profile from the file they already pick, with nothing in front of the command and
//! nothing on disk.
//!
//! `.env` holds the keys the project reads that no profile fills; `.env.qa` holds everything a
//! command run with qa gets. dev and prod also answer as `.env.development` and
//! `.env.production`, the names frameworks read.
//!
//! `env-files` in Keynook's folder lists those projects, one per line with their profiles, so
//! the server rereads it only when a project or profile changes.

use std::path::{Path, PathBuf};

use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::platform::command::CommandRunner;
use crate::private_files::write_private;
use crate::project::{EnvName, ProjectEntry};
use crate::{KeyName, SecretValue};

/// The macOS LaunchAgent's label.
pub const SERVICE_LABEL: &str = "keynook.env-files";
/// The systemd user unit on Linux.
pub const LINUX_UNIT: &str = "keynook-env-files.service";

/// The version that last started the server, in Keynook's folder.
const STARTED_VERSION_FILE: &str = "env-files-version";

/// The list the server reads.
pub fn list_file(environment: &KeynookEnvironment) -> PathBuf {
    environment.config_directory.join("env-files")
}

/// The files a project serves, each with the profile it holds; `None` is `.env`.
pub fn files(entry: &ProjectEntry) -> Vec<(String, Option<EnvName>)> {
    let mut files = vec![(".env".to_owned(), None)];
    for profile in &entry.environments {
        files.push((format!(".env.{profile}"), Some(profile.clone())));
        let long = match profile.as_str() {
            "dev" => Some(".env.development"),
            "prod" => Some(".env.production"),
            _ => None,
        };
        if let Some(long) = long {
            files.push((long.to_owned(), Some(profile.clone())));
        }
    }
    files
}

/// The list's text: each project's folder, then its profiles.
pub fn list_text(projects: &[(PathBuf, Vec<EnvName>)]) -> String {
    projects
        .iter()
        .map(|(root, profiles)| {
            let profiles: Vec<&str> = profiles.iter().map(EnvName::as_str).collect();
            format!("{}\t{}\n", root.display(), profiles.join(" "))
        })
        .collect()
}

/// The project folders in the list.
pub fn listed_roots(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| line.split('\t').next())
        .filter(|root| !root.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Writes the list, or deletes it when no project serves its files. An unchanged list isn't
/// rewritten, so the server does nothing.
pub fn write_list(environment: &KeynookEnvironment, text: &str) -> Result<()> {
    let file = list_file(environment);
    if text.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(KeynookError::new(
                format!("Couldn't delete {}: {error}", file.display()),
            )),
            _ => Ok(()),
        };
    }
    if std::fs::read_to_string(&file).is_ok_and(|current| current == text) {
        return Ok(());
    }
    write_private(&file, text.as_bytes())
        .map_err(|error| KeynookError::new(format!("Couldn't save {}: {error}", file.display())))
}

/// Whether any project serves its files, so the server must run.
pub fn any(environment: &KeynookEnvironment) -> bool {
    std::fs::metadata(list_file(environment)).is_ok_and(|m| m.len() > 0)
}

/// A .env file's text: `NAME="value"` lines, with what .env readers treat specially escaped.
pub fn render(values: &[(KeyName, SecretValue)]) -> String {
    let mut text = String::new();
    for (name, value) in values {
        let quoted = value
            .exposed()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$");
        text.push_str(&format!("{name}=\"{quoted}\"\n"));
    }
    text
}

/// Whether `path` is a named pipe, as Keynook serves, rather than a real file.
pub fn is_pipe(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_fifo())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Of a project's files, those that are real files with content of their own, which Keynook
/// leaves alone.
pub fn real_files(root: &Path, entry: &ProjectEntry) -> Vec<String> {
    files(entry)
        .into_iter()
        .map(|(file, _)| file)
        .filter(|file| std::fs::symlink_metadata(root.join(file)).is_ok_and(|m| m.is_file()))
        .collect()
}

/// Removes the pipes at a project's files, never a real file. Returns how many went.
pub fn remove_pipes(root: &Path, entry: &ProjectEntry) -> usize {
    files(entry)
        .into_iter()
        .map(|(file, _)| root.join(file))
        .filter(|path| is_pipe(path) && std::fs::remove_file(path).is_ok())
        .count()
}

/// The service's file: a LaunchAgent on macOS, a systemd user unit on Linux.
pub fn service_file(environment: &KeynookEnvironment) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(
            environment
                .home
                .join(format!("Library/LaunchAgents/{SERVICE_LABEL}.plist")),
        )
    } else if cfg!(target_os = "linux") {
        Some(
            environment
                .config_home()
                .join("systemd/user")
                .join(LINUX_UNIT),
        )
    } else {
        None
    }
}

/// What the service's file holds: keep `launcher __serve` running, from login on.
pub fn service_text(launcher: &str) -> String {
    let command = format!("{launcher} __serve");
    if cfg!(target_os = "macos") {
        let arguments: String = ["/bin/sh", "-c", &command]
            .iter()
            .map(|a| format!("    <string>{}</string>\n", xml(a)))
            .collect();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{SERVICE_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n  <key>RunAtLoad</key>\n  <true/>\n  <key>KeepAlive</key>\n  <true/>\n  <key>ThrottleInterval</key>\n  <integer>1</integer>\n  <key>ProcessType</key>\n  <string>Background</string>\n</dict>\n</plist>\n"
        )
    } else {
        format!(
            "[Unit]\nDescription=Keynook: profiles as .env files\n\n[Service]\nExecStart=/bin/sh -c \"{}\"\nRestart=always\nRestartSec=1\n\n[Install]\nWantedBy=default.target\n",
            command.replace('\\', "\\\\").replace('"', "\\\"")
        )
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The login session launchd runs the agent in.
#[cfg(target_os = "macos")]
fn gui_domain(environment: &KeynookEnvironment) -> String {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata(&environment.home).map_or(0, |m| m.uid());
    format!("gui/{uid}")
}

/// Writes the service's file and starts it. A running one restarts only when its text changed
/// or another version started it, as after an update, so it runs the new program.
pub fn start_service(
    environment: &KeynookEnvironment,
    launcher: &str,
    version: &str,
    runner: &dyn CommandRunner,
) -> Result<()> {
    let Some(file) = service_file(environment) else {
        return Err(KeynookError::new(
            "This system has no named pipes in the file system for Keynook to serve .env files.",
        ));
    };
    let text = service_text(launcher);
    let started = environment.config_directory.join(STARTED_VERSION_FILE);
    let holds = |file: &Path, expected: &str| {
        std::fs::read_to_string(file).is_ok_and(|current| current == expected)
    };
    let unchanged = holds(&file, &text) && holds(&started, version);
    if !unchanged {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| {
                KeynookError::new(format!("Couldn't create {}: {error}", folder.display()))
            })?;
        }
        std::fs::write(&file, &text).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", file.display()))
        })?;
    }
    #[cfg(target_os = "macos")]
    {
        let domain = gui_domain(environment);
        let target = format!("{domain}/{SERVICE_LABEL}");
        let running = runner
            .run("/bin/launchctl", &["print", &target], None)
            .is_ok_and(|r| r.status == 0);
        if running && unchanged {
            return Ok(());
        }
        if running {
            let _ = runner.run("/bin/launchctl", &["bootout", &target], None);
        }
        let path = file.to_string_lossy();
        let result = runner.run("/bin/launchctl", &["bootstrap", &domain, &path], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "Couldn't start the .env file server: launchctl said {}",
                result.stderr_text()
            )));
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = runner.run("systemctl", &["--user", "daemon-reload"], None);
        let action = if unchanged { "start" } else { "restart" };
        let _ = runner.run("systemctl", &["--user", "enable", LINUX_UNIT], None);
        let result = runner.run("systemctl", &["--user", action, LINUX_UNIT], None)?;
        if result.status != 0 {
            return Err(KeynookError::new(format!(
                "Couldn't start the .env file server: systemctl said {}",
                result.stderr_text()
            )));
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = runner;
    // Only once it started, so a failed restart is tried again.
    if !unchanged {
        write_private(&started, version.as_bytes()).map_err(|error| {
            KeynookError::new(format!("Couldn't save {}: {error}", started.display()))
        })?;
    }
    Ok(())
}

/// Whether the service runs; None where this system has none to ask.
pub fn service_running(
    environment: &KeynookEnvironment,
    runner: &dyn CommandRunner,
) -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        let target = format!("{}/{SERVICE_LABEL}", gui_domain(environment));
        let printed = runner
            .run("/bin/launchctl", &["print", &target], None)
            .ok()?;
        Some(printed.status == 0 && printed.stdout_text().contains("state = running"))
    }
    #[cfg(target_os = "linux")]
    {
        let _ = environment;
        let active = runner
            .run("systemctl", &["--user", "is-active", LINUX_UNIT], None)
            .ok()?;
        Some(active.status == 0)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (environment, runner);
        None
    }
}

/// Stops the service and removes its file; the server removes its pipes as it stops.
/// Returns what went wrong.
pub fn stop_service(environment: &KeynookEnvironment, runner: &dyn CommandRunner) -> Vec<String> {
    let Some(file) = service_file(environment) else {
        return Vec::new();
    };
    if !file.exists() {
        return Vec::new();
    }
    #[cfg(target_os = "macos")]
    {
        let target = format!("{}/{SERVICE_LABEL}", gui_domain(environment));
        let _ = runner.run("/bin/launchctl", &["bootout", &target], None);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = runner.run(
            "systemctl",
            &["--user", "disable", "--now", LINUX_UNIT],
            None,
        );
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = runner;
    let mut problems = Vec::new();
    if let Err(error) = std::fs::remove_file(&file) {
        problems.push(format!(
            "Couldn't delete {}: {error}",
            environment.display(&file)
        ));
    }
    #[cfg(target_os = "linux")]
    {
        let _ = runner.run("systemctl", &["--user", "daemon-reload"], None);
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(raw: &str) -> EnvName {
        EnvName::new(raw).unwrap()
    }

    #[test]
    fn each_profile_is_its_own_file_and_dev_and_prod_have_the_long_names_too() {
        let mut entry = ProjectEntry::default();
        for profile in ["dev", "qa", "prod"] {
            entry.environments.insert(env(profile));
        }
        let files: Vec<(String, Option<String>)> = files(&entry)
            .into_iter()
            .map(|(file, profile)| (file, profile.map(|p| p.to_string())))
            .collect();
        let some = |file: &str, profile: &str| (file.to_owned(), Some(profile.to_owned()));
        assert_eq!(
            files,
            vec![
                (".env".to_owned(), None),
                some(".env.dev", "dev"),
                some(".env.development", "dev"),
                some(".env.prod", "prod"),
                some(".env.production", "prod"),
                some(".env.qa", "qa"),
            ]
        );
    }

    #[test]
    fn the_list_changes_only_when_a_project_or_profile_does() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        std::fs::create_dir_all(&environment.config_directory).unwrap();
        let text = list_text(&[(PathBuf::from("/code/shop"), vec![env("dev"), env("qa")])]);
        assert_eq!(text, "/code/shop\tdev qa\n");
        assert_eq!(listed_roots(&text), vec![PathBuf::from("/code/shop")]);
        write_list(&environment, &text).unwrap();
        assert!(any(&environment));
        write_list(&environment, "").unwrap();
        assert!(!any(&environment), "no project, no list");
    }

    #[test]
    fn values_are_quoted_as_env_readers_expect() {
        let values = vec![(
            KeyName::new("A_KEY").unwrap(),
            SecretValue::new("x\"y$z\\w").unwrap(),
        )];
        assert_eq!(render(&values), "A_KEY=\"x\\\"y\\$z\\\\w\"\n");
    }

    #[test]
    fn the_service_keeps_the_server_running_by_its_full_path() {
        let text = service_text("'/opt/keynook/bin/keynook'");
        assert!(
            text.contains("'/opt/keynook/bin/keynook' __serve"),
            "{text}"
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_restart_that_failed_is_tried_again() {
        use crate::platform::command::{ProcessResult, ScriptedRunner};
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let start =
            |runner: &ScriptedRunner| start_service(&environment, "keynook", "1.0.0", runner);
        let runs = |runner: &ScriptedRunner| {
            let calls = runner.calls.lock().unwrap();
            calls.last().map(|(_, arguments, _)| arguments.join(" "))
        };
        // On both systems the third command is the one that starts it.
        let failed = ProcessResult {
            status: 1,
            ..Default::default()
        };
        let failing = ScriptedRunner::new(vec![Default::default(), Default::default(), failed]);
        assert!(start(&failing).is_err());
        let working = ScriptedRunner::default();
        start(&working).unwrap();
        assert_eq!(runs(&working), runs(&failing), "the same start, once more");
    }

    #[cfg(unix)]
    #[test]
    fn only_pipes_are_removed_never_a_real_file() {
        let root = tempfile::tempdir().unwrap();
        let mut entry = ProjectEntry::default();
        entry.environments.insert(env("qa"));
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();
        let status = std::process::Command::new("mkfifo")
            .arg(root.path().join(".env.qa"))
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(real_files(root.path(), &entry), vec![".env"]);
        assert_eq!(remove_pipes(root.path(), &entry), 1);
        assert!(root.path().join(".env").exists());
        assert!(!root.path().join(".env.qa").exists());
    }
}
