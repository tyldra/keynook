use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;
use crate::release_notes::ReleaseNotes;
use crate::remote_config::SignedRelease;

/// A published Keynook release, read from GitHub's releases API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub archive: String,
    /// How many bytes the archive has, to say how much of it is here.
    pub size: Option<u64>,
    /// When it came out.
    pub published: Option<OffsetDateTime>,
    pub notes: ReleaseNotes,
}

pub const RELEASE_FEED: &str = "https://api.github.com/repos/tyldra/keynook/releases/latest";

/// The name of this system's release archive for `version`.
pub fn archive_name(version: &str) -> String {
    let platform = if cfg!(target_os = "macos") {
        "macos".to_owned()
    } else if cfg!(windows) {
        format!("windows-{}", std::env::consts::ARCH)
    } else {
        format!("linux-{}", std::env::consts::ARCH)
    };
    let extension = if cfg!(windows) { "zip" } else { "tar.gz" };
    format!("keynook-{version}-{platform}.{extension}")
}

impl Release {
    /// The release in a `releases/latest` response, when it has this system's archive. Its SHA-256
    /// comes from the signed remote config, not from the release.
    pub fn parse(data: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        struct Asset {
            name: String,
            browser_download_url: String,
            size: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Payload {
            tag_name: String,
            draft: Option<bool>,
            prerelease: Option<bool>,
            published_at: Option<String>,
            body: Option<String>,
            assets: Vec<Asset>,
        }
        let payload: Payload = serde_json::from_slice(data).ok()?;
        if payload.draft == Some(true) || payload.prerelease == Some(true) {
            return None;
        }
        let version = payload.tag_name.strip_prefix('v')?.to_owned();
        if !is_version(&version) {
            return None;
        }
        let name = archive_name(&version);
        let asset = payload.assets.into_iter().find(|asset| {
            asset.name == name
                && asset
                    .browser_download_url
                    .starts_with("https://github.com/")
        })?;
        Some(Self {
            archive: asset.browser_download_url,
            size: asset.size,
            published: payload.published_at.as_deref().and_then(parse_rfc3339),
            notes: ReleaseNotes::parse(payload.body.as_deref().unwrap_or_default()),
            version,
        })
    }
}

/// MAJOR.MINOR.PATCH, digits only.
pub fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `version` is later than `current`, compared part by part.
pub fn is_newer(version: &str, current: &str) -> bool {
    if !is_version(version) || !is_version(current) {
        return false;
    }
    let parse = |v: &str| {
        v.split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    parse(version) > parse(current)
}

/// Where a Debian, RPM, Alpine or Arch package puts keynook.
pub const SYSTEM_PROGRAM: &str = "/usr/bin/keynook";

/// The file in Keynook's settings folder where the install script writes the path of the program
/// it installed: its receipt, as a package manager keeps its own.
pub const SCRIPT_RECEIPT: &str = "script-install";

/// Package managers get a release a while after GitHub, so a copy from one Keynook can't ask hears
/// of it this many seconds after it came out.
const MANAGERS_CATCH_UP: i64 = 24 * 60 * 60;

/// How this copy of keynook was installed, which decides how it updates and how uninstall
/// removes it: through the package manager that installed it, so its records stay true. Whoever
/// installed it left a receipt for its path; a copy without one is never replaced unasked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    /// By Homebrew: `brew upgrade keynook` updates it.
    Homebrew { brew: PathBuf },
    /// By Scoop, whose `scoop` command is in its root's shims: `scoop update keynook`.
    Scoop { scoop: PathBuf },
    /// From a Debian package, by APT: `apt-get install --only-upgrade keynook`.
    Deb,
    /// From an RPM package, by DNF: `dnf upgrade keynook`.
    Rpm,
    /// From an Alpine package, by APK: `apk upgrade keynook`.
    Apk,
    /// From an Arch package, by pacman, paru or yay: `pacman -Syu`.
    Pacman,
    /// By the install script, whose receipt names this path: Keynook replaces the file itself.
    Script(PathBuf),
    /// By hand, from an archive: Keynook replaces the file itself, only when asked to.
    Manual(PathBuf),
    /// By something Keynook has no commands for, named here: it leaves the file alone.
    Other(String),
}

/// What telling installations apart asks of the system, so tests can answer instead.
trait Probe {
    fn exists(&self, path: &Path) -> bool;
    /// What the tool prints, when it is there and succeeds.
    fn ask(&self, tool: &str, arguments: &[&str]) -> Option<String>;
    fn read(&self, path: &Path) -> Option<String>;
}

struct System;

impl Probe for System {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn ask(&self, tool: &str, arguments: &[&str]) -> Option<String> {
        if !Path::new(tool).exists() {
            return None;
        }
        let output = std::process::Command::new(tool)
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    fn read(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
}

/// A Windows path without the \\?\ prefix canonicalize adds, as people and Path write it.
fn plain(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|text| text.as_bytes().get(1) == Some(&b':'))
        .map_or_else(|| path.to_owned(), PathBuf::from)
}

impl Installation {
    /// Reads it from the real path of the running executable, and the install script's receipt
    /// in `settings`, Keynook's settings folder.
    pub fn of(executable: &Path, settings: &Path) -> Self {
        let real = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_owned());
        let receipt = std::fs::read_to_string(settings.join(SCRIPT_RECEIPT))
            .ok()
            .and_then(|text| std::fs::canonicalize(text.trim()).ok());
        Self::at(&real, receipt.as_deref(), &System)
    }

    /// The `brew` that installed this executable, when Homebrew did.
    pub fn brew_of(executable: &Path) -> Option<PathBuf> {
        let real = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_owned());
        homebrew(&real.to_string_lossy(), &System)
    }

    /// Homebrew keeps formulas in `<prefix>/Cellar/keynook/<version>/` and Scoop apps in
    /// `<root>\apps\keynook\<version>\`, each with a receipt. Linux packages put it in /usr/bin,
    /// where their package manager's database says which package owns it.
    fn at(real: &Path, receipt: Option<&Path>, system: &impl Probe) -> Self {
        // One separator, and no \\?\ prefix, which canonicalize adds on Windows.
        let text = real.to_string_lossy().replace('\\', "/");
        let text = text.strip_prefix("//?/").unwrap_or(&text);
        let lower = text.to_ascii_lowercase();
        if let Some(brew) = homebrew(text, system) {
            return Self::Homebrew { brew };
        }
        if let Some((root, folder)) = version_folder(text, &lower, "/apps/keynook/") {
            let scoop = PathBuf::from(format!("{root}/shims/scoop.cmd"));
            // Scoop 0.6 named its receipt scoop-install.json; before that it was install.json.
            let installed = ["scoop-install.json", "install.json"]
                .iter()
                .any(|receipt| system.exists(Path::new(&format!("{folder}/{receipt}"))));
            if installed && system.exists(&scoop) {
                return Self::Scoop { scoop };
            }
        }
        if text == SYSTEM_PROGRAM
            && let Some(installation) = system_package(system)
        {
            return installation;
        }
        if text.starts_with("/nix/store/") {
            return Self::Other("Nix".into());
        }
        if lower.contains("/winget/packages/") {
            return Self::Other("winget".into());
        }
        // Cargo's own receipt, beside the bin folder it installs into.
        if let Some((root, _)) = text.rsplit_once("/bin/")
            && system
                .read(Path::new(&format!("{root}/.crates.toml")))
                .is_some_and(|crates| crates.contains("\"keynook "))
        {
            return Self::Other("Cargo".into());
        }
        if receipt == Some(real) {
            return Self::Script(plain(real));
        }
        Self::Manual(plain(real))
    }

    /// The package manager's name, for messages; none for a copy Keynook replaces itself.
    pub fn manager(&self) -> Option<&str> {
        match self {
            Self::Homebrew { .. } => Some("Homebrew"),
            Self::Scoop { .. } => Some("Scoop"),
            Self::Deb => Some("APT"),
            Self::Rpm => Some("DNF"),
            Self::Apk => Some("APK"),
            Self::Pacman => Some("pacman"),
            Self::Other(name) => Some(name),
            Self::Script(_) | Self::Manual(_) => None,
        }
    }

    /// What a person does to get a new version, for the end of a message about one.
    pub fn how_to_update(&self) -> String {
        match self {
            Self::Pacman => "Run: sudo pacman -Syu (or paru, or yay)".into(),
            Self::Other(name) => format!("Update it with {name}."),
            _ => "Run: keynook update".into(),
        }
    }

    /// Why this copy doesn't install new versions by itself; none when it does.
    pub fn no_automatic_updates(&self) -> Option<String> {
        match self {
            Self::Script(_) | Self::Homebrew { .. } => None,
            Self::Manual(_) => {
                Some("Only a copy from Homebrew or the install script updates by itself.".into())
            }
            managed => Some(format!(
                "{} updates this copy.",
                managed.manager().unwrap_or("Your package manager")
            )),
        }
    }
}

/// In `text`, a path with one separator and `lower` its lower case: what comes before `marker`,
/// and the version's folder right after it.
fn version_folder<'a>(text: &'a str, lower: &str, marker: &str) -> Option<(&'a str, &'a str)> {
    let index = lower.find(marker)?;
    let start = index + marker.len();
    let end = start + text.get(start..)?.find('/')?;
    Some((text.get(..index)?, text.get(..end)?))
}

fn homebrew(text: &str, system: &impl Probe) -> Option<PathBuf> {
    let (prefix, keg) = version_folder(text, text, "/Cellar/keynook/")?;
    system
        .exists(Path::new(&format!("{keg}/INSTALL_RECEIPT.json")))
        .then(|| PathBuf::from(format!("{prefix}/bin/brew")))
}

/// Which package owns /usr/bin/keynook: Keynook's own, or someone else's under another name.
fn system_package(system: &impl Probe) -> Option<Installation> {
    let owned = |manager: &str, package: &str, installation: Installation| {
        if package == "keynook" {
            installation
        } else {
            Installation::Other(format!("{manager} (its package {package})"))
        }
    };
    // keynook: /usr/bin/keynook
    if let Some(said) = system.ask("/usr/bin/dpkg-query", &["--search", SYSTEM_PROGRAM])
        && let Some((package, _)) = said.split_once(':')
    {
        return Some(owned("APT", package, Installation::Deb));
    }
    if let Some(package) = system.ask(
        "/usr/bin/rpm",
        &[
            "--query",
            "--file",
            "--queryformat",
            "%{NAME}",
            SYSTEM_PROGRAM,
        ],
    ) {
        return Some(owned("DNF", &package, Installation::Rpm));
    }
    // /usr/bin/keynook is owned by keynook-0.10.0-r1
    if let Some(said) = system.ask("/sbin/apk", &["info", "--who-owns", SYSTEM_PROGRAM])
        && let Some(full) = said.split_whitespace().next_back()
    {
        let mut parts = full.rsplitn(3, '-');
        let package = match (parts.next(), parts.next(), parts.next()) {
            (Some(_), Some(_), Some(name)) => name,
            _ => full,
        };
        return Some(owned("APK", package, Installation::Apk));
    }
    if let Some(package) = system.ask(
        "/usr/bin/pacman",
        &["--query", "--quiet", "--owns", SYSTEM_PROGRAM],
    ) {
        return Some(owned("pacman", &package, Installation::Pacman));
    }
    None
}

/// What the update check remembers, in `update.json` next to the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    /// When GitHub last answered.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub checked: Option<OffsetDateTime>,
    /// The newest version GitHub reported then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    /// When that version came out.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub published: Option<OffsetDateTime>,
    /// The version Homebrew's tap or Scoop's bucket had then, for a copy one of them installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager_has: Option<String>,
    /// When a person was last told about a new version, so it shows at most once a day.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub told: Option<OffsetDateTime>,
    /// The install script's copy and Homebrew's install new versions by themselves. On unless
    /// someone turned it off.
    pub automatic: bool,
    /// Whether someone chose `automatic` themselves.
    pub automatic_chosen: bool,
    /// When each remote message was last shown, by id.
    #[serde(serialize_with = "serialize_shown")]
    pub shown: BTreeMap<String, OffsetDateTime>,
    /// When a check first found that version.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub found: Option<OffsetDateTime>,
    /// What it brings.
    #[serde(skip_serializing_if = "ReleaseNotes::is_empty")]
    pub notes: ReleaseNotes,
    /// The version put off in the full-screen view, and when.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offered: Option<String>,
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub postponed: Option<OffsetDateTime>,
    /// The version a person doesn't want: not offered, told about or installed unasked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
    /// The version that replaced itself unasked, until the new one has said so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_from: Option<String>,
    /// The version whose news the full-screen view last showed, or that was here first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen: Option<String>,
}

fn serialize_shown<S: serde::Serializer>(
    shown: &BTreeMap<String, OffsetDateTime>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut map = serializer.serialize_map(Some(shown.len()))?;
    for (id, when) in shown {
        map.serialize_entry(id, &rfc3339(*when))?;
    }
    map.end()
}

/// A moment as ISO 8601 in UTC, seconds only, as the Swift version wrote it.
pub fn rfc3339(when: OffsetDateTime) -> String {
    let when = when
        .to_offset(time::UtcOffset::UTC)
        .replace_nanosecond(0)
        .unwrap_or(when);
    when.format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

pub fn parse_rfc3339(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    checked: Option<String>,
    latest: Option<String>,
    published: Option<String>,
    manager_has: Option<String>,
    told: Option<String>,
    automatic: Option<bool>,
    automatic_chosen: Option<bool>,
    shown: Option<BTreeMap<String, String>>,
    found: Option<String>,
    notes: Option<ReleaseNotes>,
    offered: Option<String>,
    postponed: Option<String>,
    skipped: Option<String>,
    updated_from: Option<String>,
    seen: Option<String>,
}

impl UpdateState {
    pub fn fresh() -> Self {
        Self {
            automatic: true,
            ..Default::default()
        }
    }

    fn from_stored(stored: StoredState) -> Self {
        let chosen = stored.automatic_chosen.unwrap_or(false);
        Self {
            checked: stored.checked.as_deref().and_then(parse_rfc3339),
            latest: stored.latest,
            published: stored.published.as_deref().and_then(parse_rfc3339),
            manager_has: stored.manager_has,
            told: stored.told.as_deref().and_then(parse_rfc3339),
            // Before 0.4.1 the file saved "off" without anyone choosing it, so a value nobody
            // chose reads as on.
            automatic: if chosen {
                stored.automatic.unwrap_or(true)
            } else {
                true
            },
            automatic_chosen: chosen,
            shown: stored
                .shown
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(id, when)| parse_rfc3339(&when).map(|w| (id, w)))
                .collect(),
            found: stored.found.as_deref().and_then(parse_rfc3339),
            notes: stored.notes.unwrap_or_default(),
            offered: stored.offered,
            postponed: stored.postponed.as_deref().and_then(parse_rfc3339),
            skipped: stored.skipped,
            updated_from: stored.updated_from,
            seen: stored.seen,
        }
    }

    /// Remembers what GitHub just answered.
    pub fn record(&mut self, release: &Release, now: OffsetDateTime) {
        self.checked = Some(now);
        if self.latest.as_ref() != Some(&release.version) {
            self.found = Some(now);
        }
        self.latest = Some(release.version.clone());
        self.published = release.published;
        self.notes = release.notes.clone();
    }

    /// The version `current` replaced, the first time this is asked after an update, however that
    /// was installed.
    pub fn take_replaced(&mut self, current: &str) -> Option<String> {
        let from = [self.seen.take(), self.updated_from.take()]
            .into_iter()
            .flatten()
            .find(|from| is_newer(current, from));
        self.seen = Some(current.to_owned());
        from
    }

    /// Whether the full-screen view offers `version` to someone running `current` now. A copy
    /// that updates by itself gets some time to do so first, from when a check found it.
    pub fn may_offer(
        &self,
        version: &str,
        current: &str,
        updates_itself: bool,
        now: OffsetDateTime,
    ) -> bool {
        let within = |when: Option<OffsetDateTime>, seconds: i64| {
            when.is_some_and(|when| (0..seconds).contains(&(now - when).whole_seconds()))
        };
        let is_in_place = self.updated_from.as_deref() == Some(current);
        let is_skipped = self.skipped.as_deref() == Some(version);
        let is_put_off =
            self.offered.as_deref() == Some(version) && within(self.postponed, 24 * 60 * 60);
        let is_on_its_way = updates_itself && self.automatic && within(self.found, 10 * 60);
        !(is_in_place || is_skipped || is_put_off || is_on_its_way)
    }

    /// The version newer than `current` to tell a person about without being asked, once this copy
    /// can have it: a copy that replaces itself when the remote config lists the release
    /// (`signed`), a package manager's once that manager has it, or, when Keynook can't ask, had
    /// time to get it.
    pub fn announced(
        &self,
        current: &str,
        installation: &Installation,
        signed: Option<&SignedRelease>,
        now: OffsetDateTime,
    ) -> Option<&str> {
        let latest = self.latest.as_deref()?;
        if !is_newer(latest, current) {
            return None;
        }
        let ready = match installation {
            Installation::Script(_) | Installation::Manual(_) => {
                signed.is_some_and(|signed| signed.version == latest)
            }
            Installation::Homebrew { .. } | Installation::Scoop { .. }
                if self.manager_has.is_some() =>
            {
                return self
                    .manager_has
                    .as_deref()
                    .filter(|has| is_newer(has, current));
            }
            _ => self
                .published
                .is_some_and(|published| (now - published).whole_seconds() >= MANAGERS_CATCH_UP),
        };
        ready.then_some(latest)
    }

    /// The messages due now: a `later` one a day after it was last shown, a `done` one only once.
    pub fn due<'a>(
        &self,
        items: &'a [crate::remote_config::Item],
        now: OffsetDateTime,
    ) -> Vec<&'a crate::remote_config::Item> {
        items
            .iter()
            .filter(|item| match self.shown.get(&item.id) {
                None => true,
                Some(last) => {
                    item.dismissal != Some(crate::remote_config::Dismissal::Done)
                        && (now - *last).whole_seconds() >= 24 * 60 * 60
                }
            })
            .collect()
    }
}

/// Reads and writes `UpdateState`.
#[derive(Debug, Clone)]
pub struct UpdateStore {
    pub file: PathBuf,
}

impl UpdateStore {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("update.json"),
        }
    }

    /// The saved state; a missing or unreadable file is a fresh state.
    pub fn load(&self) -> UpdateState {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice::<StoredState>(&data).ok())
            .map(UpdateState::from_stored)
            .unwrap_or_else(UpdateState::fresh)
    }

    pub fn save(&self, state: &UpdateState) -> Result<()> {
        let data = serde_json::to_vec_pretty(state).map_err(|error| {
            KeynookError::new(format!("Couldn't save the update settings: {error}"))
        })?;
        write_private(&self.file, &data).map_err(|error| {
            KeynookError::new(format!("Couldn't save the update settings: {error}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_part_by_part() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.7.0", "0.7.0"));
        assert!(!is_newer("1.0", "0.7.0"));
        assert!(is_version("12.0.1") && !is_version("1.2.x") && !is_version("1..2"));
    }

    #[test]
    fn a_release_needs_this_systems_archive_from_github() {
        let name = archive_name("0.8.0");
        let body = format!(
            r#"{{"tag_name":"v0.8.0","assets":[{{"name":"{name}","browser_download_url":"https://github.com/a"}}],"published_at":"2026-12-01T10:00:00Z"}}"#
        );
        let release = Release::parse(body.as_bytes()).unwrap();
        assert_eq!(
            (release.version.as_str(), release.archive.as_str()),
            ("0.8.0", "https://github.com/a")
        );
        assert_eq!(release.published, parse_rfc3339("2026-12-01T10:00:00Z"));
        assert!(
            Release::parse(
                body.replace("https://github.com/a", "https://evil.example/a")
                    .as_bytes()
            )
            .is_none()
        );
        assert!(
            Release::parse(
                body.replace("v0.8.0", "v0.8.0\",\"prerelease\":true,\"x\":\"")
                    .as_bytes()
            )
            .is_none()
        );
    }

    #[test]
    fn homebrew_installs_are_found_by_their_receipt() {
        let program = Path::new("/opt/homebrew/Cellar/keynook/0.7.0/bin/keynook");
        let system = Fake {
            files: vec!["/opt/homebrew/Cellar/keynook/0.7.0/INSTALL_RECEIPT.json"],
            ..nothing()
        };
        assert_eq!(
            Installation::at(program, None, &system),
            Installation::Homebrew {
                brew: PathBuf::from("/opt/homebrew/bin/brew")
            }
        );
        // A folder named like Homebrew's, without its receipt, is an install by hand.
        assert!(matches!(
            Installation::at(program, None, &nothing()),
            Installation::Manual(_)
        ));
    }

    /// Answers from a list of files that exist, one package manager's tool and what it says, and
    /// one file's text.
    struct Fake {
        files: Vec<&'static str>,
        manager: Option<(&'static str, &'static str)>,
        text: Option<(&'static str, &'static str)>,
    }

    impl Probe for Fake {
        fn exists(&self, path: &Path) -> bool {
            self.files.iter().any(|name| Path::new(name) == path)
        }

        fn ask(&self, tool: &str, _: &[&str]) -> Option<String> {
            self.manager
                .filter(|(name, _)| *name == tool)
                .map(|(_, said)| said.to_owned())
        }

        fn read(&self, path: &Path) -> Option<String> {
            self.text
                .filter(|(name, _)| Path::new(name) == path)
                .map(|(_, text)| text.to_owned())
        }
    }

    fn nothing() -> Fake {
        Fake {
            files: Vec::new(),
            manager: None,
            text: None,
        }
    }

    #[test]
    fn scoop_installs_are_found_with_their_scoop() {
        let system = Fake {
            files: vec![
                "C:/Users/me/scoop/shims/scoop.cmd",
                "C:/Users/me/scoop/apps/keynook/0.10.0/scoop-install.json",
            ],
            ..nothing()
        };
        assert_eq!(
            Installation::at(
                Path::new(r"\\?\C:\Users\me\scoop\apps\keynook\0.10.0\keynook.exe"),
                None,
                &system
            ),
            Installation::Scoop {
                scoop: PathBuf::from("C:/Users/me/scoop/shims/scoop.cmd"),
            }
        );
        // Scoop kept somewhere else, in any case, from before 0.6.
        let system = Fake {
            files: vec![
                "D:/tools/scoop/shims/scoop.cmd",
                "D:/tools/scoop/Apps/Keynook/0.10.0/install.json",
            ],
            ..nothing()
        };
        assert_eq!(
            Installation::at(
                Path::new(r"D:\tools\scoop\Apps\Keynook\0.10.0\keynook.exe"),
                None,
                &system
            ),
            Installation::Scoop {
                scoop: PathBuf::from("D:/tools/scoop/shims/scoop.cmd"),
            }
        );
        // Scoop's folders without its receipt, and a folder named like them without Scoop, are
        // installs by hand.
        let system = Fake {
            files: vec!["C:/Users/me/scoop/shims/scoop.cmd"],
            ..nothing()
        };
        assert!(matches!(
            Installation::at(
                Path::new(r"C:\Users\me\scoop\apps\keynook\0.10.0\keynook.exe"),
                None,
                &system
            ),
            Installation::Manual(_)
        ));
        assert!(matches!(
            Installation::at(
                Path::new("/home/me/apps/keynook/bin/keynook"),
                None,
                &nothing()
            ),
            Installation::Manual(_)
        ));
    }

    #[test]
    fn a_copy_installed_by_hand_has_its_path_as_windows_shows_it() {
        for (real, shown) in [
            (r"\\?\C:\Tools\keynook.exe", r"C:\Tools\keynook.exe"),
            (
                r"\\?\UNC\server\share\keynook.exe",
                r"\\?\UNC\server\share\keynook.exe",
            ),
            ("/home/me/.local/bin/keynook", "/home/me/.local/bin/keynook"),
        ] {
            assert_eq!(
                Installation::at(Path::new(real), None, &nothing()),
                Installation::Manual(PathBuf::from(shown))
            );
        }
    }

    #[test]
    fn the_install_scripts_copy_is_the_one_its_receipt_names() {
        let program = Path::new("/home/me/.local/bin/keynook");
        assert_eq!(
            Installation::at(program, Some(program), &nothing()),
            Installation::Script(program.to_owned())
        );
        assert_eq!(
            Installation::at(program, Some(Path::new("/opt/tools/keynook")), &nothing()),
            Installation::Manual(program.to_owned())
        );
        // A package manager's copy stays that manager's, whatever a receipt says.
        let system = Fake {
            manager: Some(("/usr/bin/pacman", "keynook")),
            ..nothing()
        };
        let program = Path::new(SYSTEM_PROGRAM);
        assert_eq!(
            Installation::at(program, Some(program), &system),
            Installation::Pacman
        );
    }

    #[test]
    fn the_receipt_is_read_from_the_settings_folder() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("keynook");
        std::fs::write(&program, "").unwrap();
        assert!(matches!(
            Installation::of(&program, folder.path()),
            Installation::Manual(_)
        ));
        let receipt = folder.path().join(SCRIPT_RECEIPT);
        std::fs::write(&receipt, format!("{}\r\n", program.display())).unwrap();
        assert!(matches!(
            Installation::of(&program, folder.path()),
            Installation::Script(_)
        ));
        // Copied elsewhere, it isn't the copy the script installed.
        let copy = folder.path().join("copy");
        std::fs::write(&copy, "").unwrap();
        assert!(matches!(
            Installation::of(&copy, folder.path()),
            Installation::Manual(_)
        ));
    }

    #[test]
    fn copies_other_tools_installed_are_left_to_them() {
        let other =
            |path: &str, system: &Fake| match Installation::at(Path::new(path), None, system) {
                Installation::Other(name) => name,
                installation => panic!("{path}: {installation:?}"),
            };
        assert_eq!(
            other("/nix/store/abc-keynook-0.9.1/bin/keynook", &nothing()),
            "Nix"
        );
        assert_eq!(
            other(
                r"\\?\C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\X_y\keynook.exe",
                &nothing()
            ),
            "winget"
        );
        let cargo = Fake {
            text: Some((
                "/home/me/.cargo/.crates.toml",
                "[v1]\n\"keynook 0.9.1 (git+https://x)\" = [\"keynook\"]\n",
            )),
            ..nothing()
        };
        assert_eq!(other("/home/me/.cargo/bin/keynook", &cargo), "Cargo");
        let aur = Fake {
            manager: Some(("/usr/bin/pacman", "keynook-bin")),
            ..nothing()
        };
        assert_eq!(
            other(SYSTEM_PROGRAM, &aur),
            "pacman (its package keynook-bin)"
        );
        let installation = Installation::Other("Nix".into());
        assert_eq!(installation.how_to_update(), "Update it with Nix.");
        assert_eq!(
            installation.no_automatic_updates().unwrap(),
            "Nix updates this copy."
        );
    }

    #[test]
    fn a_package_managers_copy_hears_of_a_release_a_day_later() {
        let published = parse_rfc3339("2026-12-01T10:00:00Z").unwrap();
        let mut state = UpdateState::fresh();
        state.latest = Some("0.10.0".into());
        state.published = Some(published);
        let after = |hours| published + time::Duration::hours(hours);
        let deb = |state: &UpdateState, hours| {
            state
                .announced("0.9.1", &Installation::Deb, None, after(hours))
                .map(str::to_owned)
        };
        assert_eq!(deb(&state, 23), None);
        assert_eq!(deb(&state, 24).as_deref(), Some("0.10.0"));
        // Saved by an earlier version, before the next check says when it came out.
        state.published = None;
        assert_eq!(deb(&state, 48), None);
    }

    #[test]
    fn homebrew_and_scoop_copies_hear_of_the_version_their_tap_or_bucket_has() {
        let now = OffsetDateTime::now_utc();
        let mut state = UpdateState::fresh();
        state.latest = Some("0.10.0".into());
        state.published = Some(now);
        for copy in [
            Installation::Homebrew {
                brew: PathBuf::from("/b"),
            },
            Installation::Scoop {
                scoop: PathBuf::from("/s"),
            },
        ] {
            for (has, announced) in [
                (None, None),
                (Some("0.9.1"), None),
                (Some("0.9.2"), Some("0.9.2")),
                (Some("0.10.0"), Some("0.10.0")),
            ] {
                state.manager_has = has.map(str::to_owned);
                assert_eq!(state.announced("0.9.1", &copy, None, now), announced);
            }
        }
    }

    #[test]
    fn a_copy_that_replaces_itself_hears_of_a_release_once_it_is_signed() {
        let now = OffsetDateTime::now_utc();
        let mut state = UpdateState::fresh();
        state.latest = Some("0.10.0".into());
        let signed = |version: &str| SignedRelease {
            version: version.into(),
            sha256: BTreeMap::new(),
        };
        for copy in [
            Installation::Script(PathBuf::from("/k")),
            Installation::Manual(PathBuf::from("/k")),
        ] {
            assert_eq!(state.announced("0.9.1", &copy, None, now), None);
            assert_eq!(
                state.announced("0.9.1", &copy, Some(&signed("0.9.1")), now),
                None
            );
            assert_eq!(
                state.announced("0.9.1", &copy, Some(&signed("0.10.0")), now),
                Some("0.10.0")
            );
            assert_eq!(
                state.announced("0.10.0", &copy, Some(&signed("0.10.0")), now),
                None
            );
        }
    }

    #[test]
    fn system_packages_are_found_by_their_database() {
        let deb = Fake {
            manager: Some(("/usr/bin/dpkg-query", "keynook: /usr/bin/keynook")),
            ..nothing()
        };
        assert_eq!(
            Installation::at(Path::new(SYSTEM_PROGRAM), None, &deb),
            Installation::Deb
        );
        for (tool, said, installation) in [
            ("/usr/bin/rpm", "keynook", Installation::Rpm),
            (
                "/sbin/apk",
                "/usr/bin/keynook is owned by keynook-0.10.0-r1",
                Installation::Apk,
            ),
            ("/usr/bin/pacman", "keynook", Installation::Pacman),
        ] {
            let system = Fake {
                manager: Some((tool, said)),
                ..nothing()
            };
            assert_eq!(
                Installation::at(Path::new(SYSTEM_PROGRAM), None, &system),
                installation,
                "{tool}"
            );
        }
        // Copied to /usr/bin by hand, no package lists it.
        assert_eq!(
            Installation::at(Path::new(SYSTEM_PROGRAM), None, &nothing()),
            Installation::Manual(PathBuf::from(SYSTEM_PROGRAM))
        );
        // Elsewhere, a package database doesn't matter.
        assert!(matches!(
            Installation::at(Path::new("/home/me/.local/bin/keynook"), None, &deb),
            Installation::Manual(_)
        ));
    }

    #[test]
    fn a_version_is_offered_until_put_off_or_skipped() {
        let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
        let ago = |hours: i64| Some(now - time::Duration::hours(hours));
        let state = UpdateState::fresh();
        assert!(state.may_offer("2.1.0", "2.0.0", false, now));

        let put_off = |hours| UpdateState {
            offered: Some("2.1.0".into()),
            postponed: ago(hours),
            ..UpdateState::fresh()
        };
        assert!(!put_off(23).may_offer("2.1.0", "2.0.0", false, now));
        assert!(put_off(24).may_offer("2.1.0", "2.0.0", false, now));
        assert!(put_off(23).may_offer("2.2.0", "2.0.0", false, now));

        let skipped = UpdateState {
            skipped: Some("2.1.0".into()),
            ..UpdateState::fresh()
        };
        assert!(!skipped.may_offer("2.1.0", "2.0.0", false, now));
        assert!(skipped.may_offer("2.2.0", "2.0.0", false, now));

        // Just found: a copy that updates itself may be at it.
        let mut checked = UpdateState {
            found: ago(0),
            ..UpdateState::fresh()
        };
        assert!(!checked.may_offer("2.1.0", "2.0.0", true, now));
        assert!(checked.may_offer("2.1.0", "2.0.0", false, now));
        checked.automatic = false;
        assert!(checked.may_offer("2.1.0", "2.0.0", true, now));

        let in_place = UpdateState {
            updated_from: Some("2.0.0".into()),
            ..UpdateState::fresh()
        };
        assert!(!in_place.may_offer("2.1.0", "2.0.0", true, now));
    }

    #[test]
    fn an_update_is_news_once_whoever_installed_it() {
        let state = |seen: Option<&str>, updated_from: Option<&str>| UpdateState {
            seen: seen.map(Into::into),
            updated_from: updated_from.map(Into::into),
            ..UpdateState::fresh()
        };
        for (mut state, from) in [
            (state(None, None), None),
            (state(Some("2.0.0"), None), Some("2.0.0")),
            (state(None, Some("2.0.0")), Some("2.0.0")),
            (state(Some("1.9.0"), Some("2.0.0")), Some("1.9.0")),
            (state(Some("2.1.0"), None), None),
            (state(Some("2.2.0"), None), None),
        ] {
            assert_eq!(state.take_replaced("2.1.0").as_deref(), from);
            assert_eq!(state.take_replaced("2.1.0"), None);
        }
    }

    #[test]
    fn checking_again_does_not_put_a_found_version_off() {
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(20_000);
        let release = |version: &str| Release {
            version: version.into(),
            archive: String::new(),
            size: None,
            published: None,
            notes: ReleaseNotes::default(),
        };
        let mut state = UpdateState::fresh();
        state.record(&release("2.1.0"), now);
        let later = now + time::Duration::minutes(11);
        state.record(&release("2.1.0"), later);
        assert!(state.may_offer("2.1.0", "2.0.0", true, later));
        state.record(&release("2.2.0"), later);
        assert!(!state.may_offer("2.2.0", "2.0.0", true, later));
    }

    #[test]
    fn the_state_reads_what_the_swift_version_wrote() {
        let directory = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(directory.path());
        assert!(store.load().automatic);
        std::fs::write(
            &store.file,
            r#"{"automatic":false,"automaticChosen":false,"checked":"2026-11-29T07:00:00Z","latest":"0.7.0","shown":{"a":"2026-11-28T00:00:00Z"},"offered":"0.7.0"}"#,
        )
        .unwrap();
        let state = store.load();
        assert!(state.automatic);
        assert_eq!(state.latest.as_deref(), Some("0.7.0"));
        assert_eq!(state.shown.len(), 1);
        store.save(&state).unwrap();
        let text = std::fs::read_to_string(&store.file).unwrap();
        assert!(
            text.contains("\"checked\": \"2026-11-29T07:00:00Z\""),
            "{text}"
        );
        assert_eq!(store.load(), state);
    }
}
