use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;

/// A published Keynook release, read from GitHub's releases API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub archive: String,
    pub checksum: String,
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
    /// The release in a `releases/latest` response, when it has this system's archive and its
    /// checksum.
    pub fn parse(data: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        struct Asset {
            name: String,
            browser_download_url: String,
        }
        #[derive(Deserialize)]
        struct Payload {
            tag_name: String,
            draft: Option<bool>,
            prerelease: Option<bool>,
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
        let find = |wanted: &str| {
            payload
                .assets
                .iter()
                .find(|asset| asset.name == wanted)
                .map(|asset| asset.browser_download_url.clone())
                .filter(|url| url.starts_with("https://github.com/"))
        };
        Some(Self {
            archive: find(&name)?,
            checksum: find(&format!("{name}.sha256"))?,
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

/// Keynook's package in winget's catalog, microsoft/winget-pkgs.
pub const WINGET_ID: &str = "Tyldra.Keynook";

/// Where a Debian or RPM package puts keynook.
pub const SYSTEM_PROGRAM: &str = "/usr/bin/keynook";

/// How this copy of keynook was installed, which decides how it updates and how uninstall
/// removes it: through the package manager that installed it, so its records stay true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    /// By Homebrew: `brew upgrade keynook` updates it.
    Homebrew { brew: PathBuf },
    /// By Scoop, from `bucket` when Scoop's record names one: `scoop update keynook`.
    Scoop {
        scoop: PathBuf,
        bucket: Option<String>,
    },
    /// By winget, as the portable package [`WINGET_ID`]: `winget upgrade`. `package` is its
    /// folder's name, `Tyldra.Keynook_<source>`, which is also the product code winget gave it.
    Winget { package: String },
    /// From a Debian package, by APT: `apt-get install --only-upgrade keynook`.
    Deb,
    /// From an RPM package, by DNF: `dnf upgrade keynook`.
    Rpm,
    /// By hand: Keynook replaces the file itself.
    Manual(PathBuf),
}

/// What telling installations apart asks of the system, so tests can answer instead.
trait Probe {
    fn exists(&self, path: &Path) -> bool;
    fn read(&self, path: &Path) -> Option<Vec<u8>>;
    /// Whether the RPM database lists a keynook package.
    fn rpm_has_keynook(&self) -> bool;
}

struct System;

impl Probe for System {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }

    fn rpm_has_keynook(&self) -> bool {
        Path::new("/usr/bin/rpm").exists()
            && std::process::Command::new("/usr/bin/rpm")
                .args(["--query", "--quiet", "keynook"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    }
}

impl Installation {
    /// Reads it from the real path of the running executable.
    pub fn of(executable: &Path) -> Self {
        let real = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_owned());
        Self::at(&real, &System)
    }

    /// Homebrew keeps formulas in `<prefix>/Cellar/keynook/<version>/`, Scoop apps in
    /// `<root>\apps\keynook\<version>\`, winget portable packages in
    /// `…\WinGet\Packages\Tyldra.Keynook_<source>\`, and Debian and RPM packages put it in
    /// /usr/bin, where their databases list it.
    fn at(real: &Path, system: &impl Probe) -> Self {
        // One separator, and no \\?\ prefix, which canonicalize adds on Windows.
        let text = real.to_string_lossy().replace('\\', "/");
        let text = text.strip_prefix("//?/").unwrap_or(&text);
        let lower = text.to_ascii_lowercase();
        if let Some(index) = text.find("/Cellar/keynook/") {
            return Self::Homebrew {
                brew: PathBuf::from(format!("{}/bin/brew", &text[..index])),
            };
        }
        if let Some(index) = lower.find("/apps/keynook/") {
            let root = &text[..index];
            let scoop = PathBuf::from(format!("{root}/shims/scoop.cmd"));
            if system.exists(&scoop) {
                let after = &text[index + "/apps/keynook/".len()..];
                let version = after.split('/').next().unwrap_or_default();
                let record = format!("{root}/apps/keynook/{version}/install.json");
                // Scoop writes its record from PowerShell, which may start it with a byte order mark.
                let bucket = system
                    .read(Path::new(&record))
                    .and_then(|data| {
                        let data = data.strip_prefix("\u{feff}".as_bytes()).unwrap_or(&data);
                        serde_json::from_slice::<serde_json::Value>(data).ok()
                    })
                    .and_then(|record| record.get("bucket")?.as_str().map(str::to_owned))
                    .filter(|bucket| !bucket.is_empty());
                return Self::Scoop { scoop, bucket };
            }
        }
        let prefix = format!("{}_", WINGET_ID.to_ascii_lowercase());
        let parts: Vec<&str> = text.split('/').collect();
        if let Some(found) = parts.windows(3).find(|w| {
            w[0].eq_ignore_ascii_case("winget")
                && w[1].eq_ignore_ascii_case("packages")
                && w[2].to_ascii_lowercase().starts_with(&prefix)
        }) {
            return Self::Winget {
                package: found[2].to_owned(),
            };
        }
        if text == SYSTEM_PROGRAM {
            if system.exists(Path::new("/var/lib/dpkg/info/keynook.list")) {
                return Self::Deb;
            }
            if system.rpm_has_keynook() {
                return Self::Rpm;
            }
        }
        Self::Manual(real.to_owned())
    }

    /// The package manager's name, for messages; none for a copy installed by hand.
    pub fn manager(&self) -> Option<&'static str> {
        match self {
            Self::Homebrew { .. } => Some("Homebrew"),
            Self::Scoop { .. } => Some("Scoop"),
            Self::Winget { .. } => Some("winget"),
            Self::Deb => Some("APT"),
            Self::Rpm => Some("DNF"),
            Self::Manual(_) => None,
        }
    }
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
    /// When a person was last told about a new version, so it shows at most once a day.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub told: Option<OffsetDateTime>,
    /// Install new versions at login, through the login item. On unless someone turned it off.
    pub automatic: bool,
    /// Whether someone chose `automatic` themselves.
    pub automatic_chosen: bool,
    /// When each remote message was last shown, by id.
    #[serde(serialize_with = "serialize_shown")]
    pub shown: BTreeMap<String, OffsetDateTime>,
    /// The version the full-screen view last offered in its update dialog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offered: Option<String>,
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
    told: Option<String>,
    automatic: Option<bool>,
    automatic_chosen: Option<bool>,
    shown: Option<BTreeMap<String, String>>,
    offered: Option<String>,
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
            offered: stored.offered,
        }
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
    fn a_release_needs_this_systems_archive_and_checksum_from_github() {
        let name = archive_name("0.8.0");
        let body = format!(
            r#"{{"tag_name":"v0.8.0","assets":[{{"name":"{name}","browser_download_url":"https://github.com/a"}},{{"name":"{name}.sha256","browser_download_url":"https://github.com/b"}}]}}"#
        );
        let release = Release::parse(body.as_bytes()).unwrap();
        assert_eq!(
            (release.version.as_str(), release.archive.as_str()),
            ("0.8.0", "https://github.com/a")
        );
        assert!(
            Release::parse(
                body.replace("https://github.com/b", "https://evil.example/b")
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
    fn homebrew_installs_are_found_by_their_cellar_path() {
        assert_eq!(
            Installation::of(Path::new("/opt/homebrew/Cellar/keynook/0.7.0/bin/keynook")),
            Installation::Homebrew {
                brew: PathBuf::from("/opt/homebrew/bin/brew")
            }
        );
    }

    /// Answers from a list of files that exist, with their contents, and whether RPM lists keynook.
    struct Fake {
        files: Vec<(&'static str, &'static str)>,
        rpm: bool,
    }

    impl Probe for Fake {
        fn exists(&self, path: &Path) -> bool {
            self.files.iter().any(|(name, _)| Path::new(name) == path)
        }

        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            self.files
                .iter()
                .find(|(name, _)| Path::new(name) == path)
                .map(|(_, data)| data.as_bytes().to_vec())
        }

        fn rpm_has_keynook(&self) -> bool {
            self.rpm
        }
    }

    fn nothing() -> Fake {
        Fake {
            files: Vec::new(),
            rpm: false,
        }
    }

    #[test]
    fn scoop_installs_are_found_with_their_bucket() {
        let system = Fake {
            files: vec![
                ("C:/Users/me/scoop/shims/scoop.cmd", ""),
                (
                    "C:/Users/me/scoop/apps/keynook/0.10.0/install.json",
                    "\u{feff}{\"bucket\": \"tyldra\", \"architecture\": \"64bit\"}",
                ),
            ],
            rpm: false,
        };
        assert_eq!(
            Installation::at(
                Path::new(r"\\?\C:\Users\me\scoop\apps\keynook\0.10.0\keynook.exe"),
                &system
            ),
            Installation::Scoop {
                scoop: PathBuf::from("C:/Users/me/scoop/shims/scoop.cmd"),
                bucket: Some("tyldra".into()),
            }
        );
        // Installed from a manifest file, Scoop records no bucket.
        let system = Fake {
            files: vec![("D:/tools/scoop/shims/scoop.cmd", "")],
            rpm: false,
        };
        assert_eq!(
            Installation::at(
                Path::new(r"D:\tools\scoop\Apps\Keynook\0.10.0\keynook.exe"),
                &system
            ),
            Installation::Scoop {
                scoop: PathBuf::from("D:/tools/scoop/shims/scoop.cmd"),
                bucket: None,
            }
        );
        // A folder named like Scoop's, without Scoop, is an install by hand.
        assert!(matches!(
            Installation::at(Path::new("/home/me/apps/keynook/bin/keynook"), &nothing()),
            Installation::Manual(_)
        ));
    }

    #[test]
    fn winget_installs_are_found_by_their_package_folder() {
        for (path, package) in [
            (
                r"\\?\C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Tyldra.Keynook_Microsoft.Winget.Source_8wekyb3d8bbwe\keynook.exe",
                "Tyldra.Keynook_Microsoft.Winget.Source_8wekyb3d8bbwe",
            ),
            (
                r"C:\Program Files\WinGet\Packages\tyldra.keynook_Microsoft.Winget.Source_8wekyb3d8bbwe\keynook.exe",
                "tyldra.keynook_Microsoft.Winget.Source_8wekyb3d8bbwe",
            ),
            // Installed from a manifest file, winget names no source.
            (
                r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Tyldra.Keynook__DefaultSource\keynook.exe",
                "Tyldra.Keynook__DefaultSource",
            ),
        ] {
            assert_eq!(
                Installation::at(Path::new(path), &nothing()),
                Installation::Winget {
                    package: package.into()
                },
                "{path}"
            );
        }
        // Another package's folder is not Keynook's.
        assert!(matches!(
            Installation::at(
                Path::new(
                    r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\Tyldra.KeynookBeta_x\keynook.exe"
                ),
                &nothing()
            ),
            Installation::Manual(_)
        ));
    }

    #[test]
    fn system_packages_are_found_by_their_database() {
        let deb = Fake {
            files: vec![("/var/lib/dpkg/info/keynook.list", "/usr/bin/keynook\n")],
            rpm: false,
        };
        assert_eq!(
            Installation::at(Path::new(SYSTEM_PROGRAM), &deb),
            Installation::Deb
        );
        let rpm = Fake {
            files: Vec::new(),
            rpm: true,
        };
        assert_eq!(
            Installation::at(Path::new(SYSTEM_PROGRAM), &rpm),
            Installation::Rpm
        );
        // Copied to /usr/bin by hand, no package lists it.
        assert_eq!(
            Installation::at(Path::new(SYSTEM_PROGRAM), &nothing()),
            Installation::Manual(PathBuf::from(SYSTEM_PROGRAM))
        );
        // Elsewhere, a package database doesn't matter.
        assert!(matches!(
            Installation::at(Path::new("/home/me/.local/bin/keynook"), &deb),
            Installation::Manual(_)
        ));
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
