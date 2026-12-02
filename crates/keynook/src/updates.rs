//! Looking for a new version, installing it, and the maintainers' messages.

use std::path::Path;
use std::process::{Command, Stdio};

use keynook_core::KeynookError;
use keynook_core::remote_config::{self, Context as RemoteContext, Item, Placement, RemoteConfig};
use keynook_core::updates::{
    Installation, RELEASE_FEED, Release, UpdateStore, archive_name, is_newer,
};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::context::{Context, VERSION};
use crate::installers::{self, Done};
use crate::terminal::{self, Stream};

/// Background checks wait this long after the last one, in seconds.
const INTERVAL: i64 = 60 * 60;

pub fn is_disabled() -> bool {
    ["KEYNOOK_NO_UPDATE_CHECK", "CI"]
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|v| !v.is_empty()))
}

/// HTTPS from GitHub only, failing on an HTTP error, within a minute.
fn fetch(url: &str, accept: Option<&str>) -> Result<Vec<u8>, KeynookError> {
    let allowed = [
        "https://github.com/",
        "https://api.github.com/",
        "https://raw.githubusercontent.com/",
    ];
    if !allowed.iter().any(|prefix| url.starts_with(prefix)) {
        return Err(KeynookError::new(format!(
            "Refusing to download from {url}."
        )));
    }
    let mut command = Command::new("curl");
    command.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--max-time",
        "60",
    ]);
    if let Some(accept) = accept {
        command.args(["--header", &format!("Accept: {accept}")]);
    }
    let output = command
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| KeynookError::new(format!("Couldn't run curl to check for updates: {e}")))?;
    if !output.status.success() {
        return Err(KeynookError::new(format!(
            "Couldn't reach GitHub to check for updates (curl exit {}).",
            output.status.code().unwrap_or(-1)
        )));
    }
    Ok(output.stdout)
}

/// The newest release on GitHub.
pub fn latest() -> Result<Release, KeynookError> {
    Release::parse(&fetch(RELEASE_FEED, Some("application/vnd.github+json"))?).ok_or_else(|| {
        KeynookError::new(
            "GitHub didn't list a Keynook release with its archive and checksum for this system.",
        )
    })
}

/// Asks GitHub now and remembers the answer; with `install` and automatic updates on, installs a
/// newer version. The login item runs this from keynook publish at each login.
pub fn check_now(install: bool) -> Result<(), KeynookError> {
    let context = Context::current();
    // The remote config changes without a release, so it is read on the same schedule.
    refresh_remote_config(&context.environment.config_directory);
    let store = UpdateStore::new(&context.environment.config_directory);
    let mut state = store.load();
    let release = latest()?;
    state.checked = Some(OffsetDateTime::now_utc());
    state.latest = Some(release.version.clone());
    store.save(&state)?;
    if !install || !state.automatic || !is_newer(&release.version, VERSION) {
        return Ok(());
    }
    match install_release(&release, &context.executable, true)? {
        Some(Done::Now) => terminal::say(&format!(
            "Updated Keynook from {VERSION} to {}.",
            release.version
        )),
        Some(Done::WhenKeynookEnds) => terminal::say(&format!(
            "Updating Keynook from {VERSION} to {} once this keynook ends.",
            release.version
        )),
        // Linux packages need a password: keynook update, or the system's updates, install it.
        None => {}
    }
    Ok(())
}

/// Starts a background check when the last one is over an hour old, so a command never waits for
/// the network.
pub fn check_in_background(context: &Context) {
    if is_disabled() {
        return;
    }
    let state = UpdateStore::new(&context.environment.config_directory).load();
    if state
        .checked
        .is_some_and(|checked| (OffsetDateTime::now_utc() - checked).whole_seconds() < INTERVAL)
    {
        return;
    }
    let _ = Command::new(&context.executable)
        .arg("__check-updates")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Downloads the remote config and keeps it when its signature checks out. Offline, the copy on
/// disk stays.
fn refresh_remote_config(directory: &Path) {
    let (Ok(data), Ok(signature)) = (
        fetch(remote_config::FEED_URL, None),
        fetch(remote_config::SIGNATURE_URL, None),
    ) else {
        return;
    };
    if remote_config::verify(&data, &signature, remote_config::PUBLIC_KEY).is_some() {
        let _ = remote_config::save(&data, &signature, directory);
    }
}

/// The remote config in use: the last verified copy on disk.
pub fn remote() -> (RemoteConfig, RemoteContext) {
    let context = Context::current();
    let config = remote_config::cached(&context.environment.config_directory).unwrap_or_default();
    (
        config,
        RemoteContext::current(VERSION, Path::new(&context.executable)),
    )
}

/// The remote messages due now for `placement`, marked as shown.
pub fn due_messages(placement: Option<Placement>) -> Vec<Item> {
    if is_disabled() {
        return Vec::new();
    }
    let (config, remote) = remote();
    let items: Vec<Item> = config
        .items_for(&remote, placement)
        .into_iter()
        .cloned()
        .collect();
    if items.is_empty() {
        return items;
    }
    let store = UpdateStore::new(&Context::current().environment.config_directory);
    let mut state = store.load();
    let due: Vec<Item> = state.due(&items, remote.now).into_iter().cloned().collect();
    for item in &due {
        state.shown.insert(item.id.clone(), remote.now);
    }
    if !due.is_empty() {
        let _ = store.save(&state);
    }
    due
}

/// What the full-screen view shows at start: a newer version first, else a remote message.
pub fn announcement() -> Option<String> {
    if let Some(notice) = notice() {
        return Some(notice);
    }
    let item = due_messages(None).into_iter().next()?;
    Some(if item.commands.as_ref().is_some_and(|c| !c.is_empty()) {
        format!("{}. See the steps with keynook news", item.title)
    } else {
        format!("{}. {}", item.title, item.body)
    })
}

/// The line that says a newer version is out, once a day at most. Marks it as said.
pub fn notice() -> Option<String> {
    if is_disabled() {
        return None;
    }
    let store = UpdateStore::new(&Context::current().environment.config_directory);
    let mut state = store.load();
    let latest = state
        .latest
        .clone()
        .filter(|latest| is_newer(latest, VERSION))?;
    let now = OffsetDateTime::now_utc();
    if state
        .told
        .is_some_and(|told| (now - told).whole_seconds() < 24 * 60 * 60)
    {
        return None;
    }
    state.told = Some(now);
    let _ = store.save(&state);
    Some(format!(
        "Keynook {latest} is out; you have {VERSION}. Run: keynook update"
    ))
}

/// After a command typed in a terminal: start a background check if one is due, and say once a
/// day when a newer version is out. Never in a pipe or a script.
pub fn after_command() {
    if !terminal::is_terminal(Stream::Out) || !terminal::is_terminal(Stream::Err) {
        return;
    }
    check_in_background(&Context::current());
    if let Some(notice) = notice() {
        terminal::dim(&notice);
    }
    for item in due_messages(Some(Placement::Prompt)) {
        for line in item.lines() {
            terminal::dim(&line);
        }
    }
}

/// Installs `release`: a copy installed by hand replaces itself, any other updates through its
/// package manager. None when it waits for a person: Linux packages need a password, which the
/// login item's `quiet` update never asks for.
pub fn install_release(
    release: &Release,
    executable: &str,
    quiet: bool,
) -> Result<Option<Done>, KeynookError> {
    let installation = Installation::of(Path::new(executable));
    if let Installation::Manual(binary) = &installation {
        replace(binary, release)?;
        if !quiet {
            terminal::say(&format!("Updated Keynook to {}.", release.version));
        }
        return Ok(Some(Done::Now));
    }
    let manager = installation.manager().unwrap_or("its package manager");
    if !quiet {
        terminal::say(&format!(
            "Updating Keynook to {} with {manager}…",
            release.version
        ));
    }
    let done = installers::update(&installation, quiet)?;
    if !quiet && done == Some(Done::WhenKeynookEnds) {
        terminal::say(&format!(
            "{manager} installs it as soon as this keynook ends. Run keynook again after that."
        ));
    }
    Ok(done)
}

/// Downloads the release, checks it against its published SHA-256 (and on macOS its code
/// signature), and that it is the version it claims, then moves it over the installed copy.
fn replace(binary: &Path, release: &Release) -> Result<(), KeynookError> {
    let folder = binary
        .parent()
        .ok_or_else(|| KeynookError::new("Can't find keynook's folder."))?;
    let staging = folder.join(format!(".keynook-update-{}", std::process::id()));
    std::fs::create_dir_all(&staging).map_err(|_| {
        KeynookError::with_hint(
            format!(
                "Can't replace {}: the folder isn't writable.",
                binary.display()
            ),
            format!(
                "Download {} from the release page and install it by hand.",
                archive_name(&release.version)
            ),
        )
    })?;
    let result = (|| {
        let archive_path = staging.join(archive_name(&release.version));
        let archive = fetch(&release.archive, None)?;
        let expected = String::from_utf8_lossy(&fetch(&release.checksum, None)?)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let actual: String = Sha256::digest(&archive)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if expected.len() != 64 || actual != expected {
            return Err(KeynookError::new(
                "The download doesn't match its published checksum; nothing was changed.",
            ));
        }
        std::fs::write(&archive_path, &archive).map_err(|e| KeynookError::new(e.to_string()))?;
        let program = if cfg!(windows) {
            "keynook.exe"
        } else {
            "keynook"
        };
        run(
            Path::new("tar"),
            &[
                "-xf",
                &archive_path.to_string_lossy(),
                "-C",
                &staging.to_string_lossy(),
                program,
            ],
            true,
        )?;
        let new = staging.join(program);
        if cfg!(target_os = "macos") {
            run(
                Path::new("/usr/bin/codesign"),
                &["--verify", "--strict", &new.to_string_lossy()],
                true,
            )?;
            let signature = output(
                Path::new("/usr/bin/codesign"),
                &["-d", "--verbose=2", &new.to_string_lossy()],
            )?;
            if !signature.contains("Identifier=com.tyldra.keynook") {
                return Err(KeynookError::new(
                    "The download isn't signed as Keynook; nothing was changed.",
                ));
            }
        }
        if output(&new, &["--version"])?.trim() != release.version {
            return Err(KeynookError::new(format!(
                "The download isn't Keynook {}; nothing was changed.",
                release.version
            )));
        }
        if cfg!(windows) {
            // A running program can be renamed but not replaced.
            let aside = binary.with_extension("old");
            let _ = std::fs::remove_file(&aside);
            std::fs::rename(binary, &aside).map_err(|e| KeynookError::new(e.to_string()))?;
        }
        std::fs::rename(&new, binary).map_err(|e| KeynookError::new(e.to_string()))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

pub(crate) fn run(tool: &Path, arguments: &[&str], quiet: bool) -> Result<(), KeynookError> {
    let mut command = Command::new(tool);
    command.args(arguments);
    if quiet {
        command.stdout(Stdio::null()).stderr(Stdio::null());
    }
    let status = command
        .status()
        .map_err(|e| KeynookError::new(format!("Couldn't run {}: {e}", tool.display())))?;
    if !status.success() {
        let name = tool
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(KeynookError::new(format!(
            "{name} {} failed (exit {}).",
            arguments.first().copied().unwrap_or(""),
            status.code().unwrap_or(-1)
        )));
    }
    Ok(())
}

/// A tool's stdout and stderr together.
fn output(tool: &Path, arguments: &[&str]) -> Result<String, KeynookError> {
    let result = Command::new(tool)
        .args(arguments)
        .output()
        .map_err(|e| KeynookError::new(e.to_string()))?;
    if !result.status.success() {
        return Err(KeynookError::new(format!(
            "{} failed (exit {}).",
            tool.display(),
            result.status.code().unwrap_or(-1)
        )));
    }
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    ))
}
