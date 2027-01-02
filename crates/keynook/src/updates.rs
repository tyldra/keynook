//! Looking for a new version, installing it, and the maintainers' messages.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use keynook_core::KeynookError;
use keynook_core::release_notes::ReleaseNotes;
use keynook_core::remote_config::{self, Context as RemoteContext, Item, Placement, RemoteConfig};
use keynook_core::updates::{
    Installation, RELEASE_FEED, Release, UpdateState, UpdateStore, archive_name, is_newer,
    is_version,
};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::context::{Context, VERSION};
use crate::installers::{self, Done};
use crate::terminal::{self, Stream};

/// Background checks wait this long after the last one, in seconds.
const INTERVAL: i64 = 60 * 60;
/// Opening the full-screen view checks at once, this many seconds after the last one at least:
/// GitHub answers 60 times an hour.
const BETWEEN_OPENINGS: i64 = 60;

/// This version's changelog, for what's new after an update.
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// How far an update is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// In percent, once the size is known.
    Downloading(Option<u8>),
    Installing,
}

/// Told each step; false stops a download.
pub type Watch<'a> = &'a mut dyn FnMut(Step) -> bool;

pub fn is_disabled() -> bool {
    ["KEYNOOK_NO_UPDATE_CHECK", "CI"]
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|v| !v.is_empty()))
}

/// HTTPS from GitHub only, failing on an HTTP error, and within 20 seconds when nothing arrives.
fn curl(url: &str) -> Result<Command, KeynookError> {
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
        "--connect-timeout",
        "15",
        "--speed-limit",
        "1000",
        "--speed-time",
        "20",
        "--max-time",
        "600",
    ]);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

fn no_curl(error: std::io::Error) -> KeynookError {
    KeynookError::new(format!("Couldn't run curl to check for updates: {error}"))
}

fn reached(status: std::process::ExitStatus) -> Result<(), KeynookError> {
    if status.success() {
        return Ok(());
    }
    Err(KeynookError::new(format!(
        "Couldn't reach GitHub to check for updates (curl exit {}).",
        status.code().unwrap_or(-1)
    )))
}

fn fetch(url: &str, accept: Option<&str>) -> Result<Vec<u8>, KeynookError> {
    let mut command = curl(url)?;
    if let Some(accept) = accept {
        command.args(["--header", &format!("Accept: {accept}")]);
    }
    let output = command.arg(url).output().map_err(no_curl)?;
    reached(output.status)?;
    Ok(output.stdout)
}

/// Downloads `url` into `path` and tells `watch` how much of its `size` is there.
fn download(url: &str, path: &Path, size: Option<u64>, watch: Watch) -> Result<(), KeynookError> {
    let file = std::fs::File::create(path).map_err(|e| KeynookError::new(e.to_string()))?;
    let into = file
        .try_clone()
        .map_err(|e| KeynookError::new(e.to_string()))?;
    let mut child = curl(url)?.arg(url).stdout(into).spawn().map_err(no_curl)?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return reached(status),
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                return Err(no_curl(error));
            }
        }
        let here = file.metadata().map_or(0, |data| data.len());
        let percent = size
            .filter(|&size| size > 0)
            .map(|size| (here.saturating_mul(100) / size).min(100) as u8);
        if !watch(Step::Downloading(percent)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(KeynookError::new("Stopped; nothing was changed."));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The newest release on GitHub.
pub fn latest() -> Result<Release, KeynookError> {
    Release::parse(&fetch(RELEASE_FEED, Some("application/vnd.github+json"))?).ok_or_else(|| {
        KeynookError::new("GitHub didn't list a Keynook release with its archive for this system.")
    })
}

/// How this copy was installed.
pub fn installation(context: &Context) -> Installation {
    Installation::of(
        Path::new(&context.executable),
        &context.environment.config_directory,
    )
}

/// Asks GitHub now and remembers the answer; with automatic updates on, installs a newer version
/// over the install script's copy or through Homebrew, once its release is signed. Any other copy
/// gets only the notice. `check_in_background` starts it, after a command in a terminal and while
/// the full-screen view is open.
pub fn check_now() -> Result<(), KeynookError> {
    let context = Context::current();
    // The remote config changes without a release, so it is read on the same schedule.
    refresh_remote_config(&context.environment.config_directory);
    let store = UpdateStore::new(&context.environment.config_directory);
    let mut state = store.load();
    let release = latest()?;
    state.record(&release, OffsetDateTime::now_utc());
    let newer = is_newer(&release.version, VERSION);
    let installation = installation(&context);
    state.manager_has = if newer {
        manager_has(&installation)
    } else {
        None
    };
    store.save(&state)?;
    if !newer || !state.automatic || state.skipped.as_ref() == Some(&release.version) {
        return Ok(());
    }
    let Some(sha256) = signed_sha256(&context, &release.version) else {
        return Ok(());
    };
    match &installation {
        Installation::Script(binary) => {
            replace(&context, binary, &release, &sha256, &mut |_| true)?;
        }
        Installation::Homebrew { brew }
            if state.manager_has.as_deref() == Some(release.version.as_str())
                && !installers::is_pinned(brew)
                && installed_from_tap(&context) =>
        {
            let _lock = lock(&context)?;
            installers::update_unasked(brew, &sha256)?;
            newly_installed(&installation, &release.version)?;
        }
        _ => return Ok(()),
    }
    // That took a while; a person may have changed a setting meanwhile.
    let mut state = store.load();
    state.updated_from = Some(VERSION.into());
    store.save(&state)
}

/// Whether Homebrew installed this copy from tyldra's tap, not from someone else's formula.
fn installed_from_tap(context: &Context) -> bool {
    RemoteContext::current(VERSION, Path::new(&context.executable))
        .installed_from
        .is_some_and(|tap| tap == installers::TAP)
}

/// The version Homebrew's tap or Scoop's bucket has now, for a copy one of them installed. Both
/// name it in the address they download from.
fn manager_has(installation: &Installation) -> Option<String> {
    let address = match installation {
        Installation::Homebrew { .. } => installers::FORMULA,
        Installation::Scoop { .. } => installers::MANIFEST,
        _ => return None,
    };
    let text = String::from_utf8(fetch(address, None).ok()?).ok()?;
    let (_, rest) = text.split_once("/keynook/releases/download/v")?;
    let version = rest.split_once('/')?.0;
    is_version(version).then(|| version.to_owned())
}

/// The SHA-256 the signed remote config gives this system's archive of `version`; none until the
/// maintainers have signed that release.
fn signed_sha256(context: &Context, version: &str) -> Option<String> {
    remote_config::cached(&context.environment.config_directory)?
        .release
        .filter(|release| release.version == version)?
        .sha256
        .remove(&archive_name(version))
}

/// The newer version to tell this person about without being asked, if any.
pub fn announced(context: &Context, state: &UpdateState) -> Option<String> {
    // Cheaper than finding how this copy was installed, and usually the end of it.
    if !is_newer(state.latest.as_deref()?, VERSION) {
        return None;
    }
    let signed = remote_config::cached(&context.environment.config_directory)
        .and_then(|config| config.release);
    state
        .announced(
            VERSION,
            &installation(context),
            signed.as_ref(),
            OffsetDateTime::now_utc(),
        )
        .map(str::to_owned)
}

/// On Windows, deletes the program an update set aside under its .old name. It stays while a
/// keynook still runs from it, so each start tries.
#[cfg(windows)]
pub fn remove_replaced_program() {
    if let Ok(program) = std::env::current_exe() {
        let _ = std::fs::remove_file(program.with_extension("old"));
    }
}

/// Starts a background check when the last one is over an hour old, so a command never waits for
/// the network.
pub fn check_in_background(context: &Context) {
    check_after(INTERVAL, context);
}

/// The same for the full-screen view as it opens, however recent the last check is.
pub fn check_on_opening(context: &Context) {
    check_after(BETWEEN_OPENINGS, context);
}

fn check_after(seconds: i64, context: &Context) {
    if is_disabled() {
        return;
    }
    let state = UpdateStore::new(&context.environment.config_directory).load();
    if state
        .checked
        .is_some_and(|checked| (OffsetDateTime::now_utc() - checked).whole_seconds() < seconds)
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
    let _ = remote_config::keep(&data, &signature, directory);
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

/// The version this one replaced and what this one brings, the first time the full-screen view
/// opens after an update. It needs no network.
pub fn news(context: &Context) -> Option<(String, ReleaseNotes)> {
    let store = UpdateStore::new(&context.environment.config_directory);
    let before = store.load();
    let mut state = before.clone();
    let from = state.take_replaced(VERSION);
    if state != before {
        let _ = store.save(&state);
    }
    Some((from?, ReleaseNotes::of(CHANGELOG, VERSION)?))
}

/// The remote message the full-screen view shows at start. What's new and a newer version have
/// panels of their own.
pub fn announcement() -> Option<String> {
    let item = due_messages(None).into_iter().next()?;
    Some(if item.commands.as_ref().is_some_and(|c| !c.is_empty()) {
        format!("{}. See the steps with keynook news", item.title)
    } else {
        format!("{}. {}", item.title, item.body)
    })
}

/// The line that says Keynook updated itself, once.
fn updated_itself(store: &UpdateStore) -> Option<String> {
    let mut state = store.load();
    let from = state
        .updated_from
        .clone()
        .filter(|from| is_newer(VERSION, from))?;
    state.updated_from = None;
    // The full-screen view still has to say what's new.
    state.seen.get_or_insert_with(|| from.clone());
    let _ = store.save(&state);
    Some(format!("Keynook updated itself from {from} to {VERSION}."))
}

/// The line that says Keynook updated itself, once, or that a newer version is out, once a day at
/// most. Marks it as said.
pub fn notice() -> Option<String> {
    if is_disabled() {
        return None;
    }
    let context = Context::current();
    let store = UpdateStore::new(&context.environment.config_directory);
    if let Some(updated) = updated_itself(&store) {
        return Some(updated);
    }
    let mut state = store.load();
    let now = OffsetDateTime::now_utc();
    if state
        .told
        .is_some_and(|told| (now - told).whole_seconds() < 24 * 60 * 60)
    {
        return None;
    }
    let latest =
        announced(&context, &state).filter(|version| state.skipped.as_ref() != Some(version))?;
    state.told = Some(now);
    let _ = store.save(&state);
    Some(format!(
        "Keynook {latest} is out; you have {VERSION}. {}",
        installation(&context).how_to_update()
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

/// Installs `release`, as a person asked: a copy from the install script or by hand replaces
/// itself, any other updates through its package manager.
pub fn install_release(release: &Release, context: &Context) -> Result<Done, KeynookError> {
    let installation = installation(context);
    if let Installation::Script(binary) | Installation::Manual(binary) = &installation {
        let mut shown = None;
        let result = replace_itself(context, binary, release, &mut |step| {
            if shown != Some(step) {
                shown = Some(step);
                terminal::progress(&match step {
                    Step::Downloading(Some(percent)) => format!("Downloading, {percent}%"),
                    Step::Downloading(None) => "Downloading".to_owned(),
                    Step::Installing => "Installing".to_owned(),
                });
            }
            true
        });
        terminal::progress("");
        result?;
        terminal::say(&format!("Updated Keynook to {}.", release.version));
        clean_up_with(binary);
        return Ok(Done::Now);
    }
    let manager = installation.manager().unwrap_or("its package manager");
    match &installation {
        // These stop before anything runs.
        Installation::Pacman | Installation::Other(_) => {}
        _ => terminal::say(&format!(
            "Updating Keynook to {} with {manager}…",
            release.version
        )),
    }
    let done = installers::update(&installation)?;
    match &done {
        Done::Now => {
            terminal::say(&format!(
                "Updated Keynook to {}.",
                newly_installed(&installation, &release.version)?
            ));
            if let Some(program) = installers::program(&installation) {
                clean_up_with(&program);
            }
        }
        Done::WhenKeynookEnds => terminal::say(&format!(
            "{manager} installs it as soon as this keynook ends. Run keynook again after that."
        )),
    }
    Ok(done)
}

/// Replaces this copy with `release`, once its maintainers have signed it.
pub fn replace_itself(
    context: &Context,
    binary: &Path,
    release: &Release,
    watch: Watch,
) -> Result<(), KeynookError> {
    refresh_remote_config(&context.environment.config_directory);
    let sha256 = signed_sha256(context, &release.version).ok_or_else(|| {
        KeynookError::with_hint(
            format!(
                "Keynook {} is out, but its maintainers haven't signed it for updates yet; nothing was changed.",
                release.version
            ),
            "Try again later.",
        )
    })?;
    replace(context, binary, release, &sha256, watch)
}

/// The program to open again after an update; none while the update waits for this one to end.
pub fn updated_program(context: &Context) -> Option<std::path::PathBuf> {
    match installation(context) {
        Installation::Script(binary) | Installation::Manual(binary) => Some(binary),
        installation => installers::program(&installation),
    }
}

/// Has the new program remove what older versions left, now rather than at its first
/// command. It says nothing unless something failed.
pub fn clean_up_with(program: &Path) {
    let _ = Command::new(program)
        .arg("__upgrade")
        .stdin(Stdio::null())
        .status();
}

/// The version a package manager just installed, as that program says it. A manager succeeds when
/// it has nothing newer to install, so its word isn't enough.
fn newly_installed(installation: &Installation, wanted: &str) -> Result<String, KeynookError> {
    let manager = installation.manager().unwrap_or("Your package manager");
    let installed = installers::program(installation)
        .and_then(|program| output(&program, &["--version"]).ok())
        .map(|said| said.trim().to_owned())
        .unwrap_or_default();
    if is_newer(&installed, VERSION) {
        return Ok(installed);
    }
    Err(KeynookError::with_hint(
        format!("{manager} doesn't have Keynook {wanted} yet; you still have {VERSION}."),
        "Try again later: package managers get a release a while after it comes out.",
    ))
}

/// Held while an update runs: two terminals' checks can find the same release at once. The system
/// lets go of it when this process ends, however it ends. The settings folder exists, since the
/// signed checksum came from it.
fn lock(context: &Context) -> Result<std::fs::File, KeynookError> {
    let path = context.environment.config_directory.join("update.lock");
    let lock = std::fs::File::create(path).map_err(|e| KeynookError::new(e.to_string()))?;
    if lock.try_lock().is_err() {
        return Err(KeynookError::new("Keynook is already updating itself."));
    }
    Ok(lock)
}

/// Downloads the release, checks it against its signed SHA-256 (and on macOS its code signature),
/// and that it is the version it claims, then moves it over the installed copy.
fn replace(
    context: &Context,
    binary: &Path,
    release: &Release,
    sha256: &str,
    watch: Watch,
) -> Result<(), KeynookError> {
    let _lock = lock(context)?;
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
        download(&release.archive, &archive_path, release.size, watch)?;
        watch(Step::Installing);
        let archive = std::fs::read(&archive_path).map_err(|e| KeynookError::new(e.to_string()))?;
        let actual: String = Sha256::digest(&archive)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != sha256.to_lowercase() {
            return Err(KeynookError::new(
                "The download doesn't match its signed checksum; nothing was changed.",
            ));
        }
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
            return std::fs::rename(&new, binary).map_err(|e| {
                let _ = std::fs::rename(&aside, binary);
                KeynookError::new(e.to_string())
            });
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
pub(crate) fn output(tool: &Path, arguments: &[&str]) -> Result<String, KeynookError> {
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn an_update_counts_only_when_the_program_says_so() {
        let prefix = tempfile::tempdir().unwrap();
        let installation = Installation::Homebrew {
            brew: prefix.path().join("bin/brew"),
        };
        let says = |version: &str| {
            let folder = prefix.path().join("opt/keynook/bin");
            std::fs::create_dir_all(&folder).unwrap();
            let program = folder.join("keynook");
            std::fs::write(&program, format!("#!/bin/sh\necho {version}\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            newly_installed(&installation, "99.0.0")
        };
        assert_eq!(says("99.0.0").unwrap(), "99.0.0");
        let error = says(VERSION).unwrap_err();
        assert_eq!(
            error.message,
            format!("Homebrew doesn't have Keynook 99.0.0 yet; you still have {VERSION}.")
        );
    }
}
