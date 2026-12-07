use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::error::Result;
use crate::private_files::{make_private_directory, write_private};
use crate::updates::{Installation, is_newer, parse_rfc3339};

/// What the maintainers can change in Keynook without a release: messages shown after commands
/// and in the full-screen view, feature flags and tunable values. It is read from a signed file
/// on the repository's `feed` branch (`app.json`), and only text and commands to show travel in it;
/// nothing in it runs. A file whose signature doesn't check out is ignored.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct RemoteConfig {
    /// Goes up with every signature, so an older file served again can't replace a newer one.
    #[serde(default)]
    pub serial: u64,
    /// The app the file is for: one key signs several apps' files.
    pub app: Option<String>,
    pub items: Vec<Item>,
    /// Features shipped switched off, or to switch off: name to state.
    #[serde(default)]
    pub flags: BTreeMap<String, Flag>,
    /// Numbers Keynook reads instead of a built-in default: name to value.
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// The release that copies which replace themselves may install.
    pub release: Option<SignedRelease>,
}

/// A release's archives, named and hashed here so that the signature on this file covers them: a
/// release page alone, even a tampered one, can't give a copy a new program.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SignedRelease {
    pub version: String,
    /// Each archive's name and SHA-256, in hexadecimal.
    pub sha256: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    /// After a command typed in a terminal, and in the full-screen view's status line.
    Prompt,
    /// Only in the full-screen view's status line.
    Banner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dismissal {
    /// Shown again a day later, while its conditions hold.
    Later,
    /// Shown once.
    Done,
}

/// A message.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Item {
    pub id: String,
    pub placement: Placement,
    pub title: String,
    pub body: String,
    /// Shown indented under the message, to copy into a terminal.
    pub commands: Option<Vec<String>>,
    pub link: Option<String>,
    pub dismissal: Option<Dismissal>,
    pub when: Option<Conditions>,
    /// Not shown after this moment.
    #[serde(default, deserialize_with = "deserialize_date")]
    pub until: Option<OffsetDateTime>,
}

fn deserialize_date<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<OffsetDateTime>, D::Error> {
    let text: Option<String> = Option::deserialize(deserializer)?;
    match text {
        None => Ok(None),
        Some(text) => parse_rfc3339(&text)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("not an ISO 8601 date")),
    }
}

impl Item {
    /// The link, when it is a web page; anything else is never shown.
    pub fn web_link(&self) -> Option<&str> {
        self.link
            .as_deref()
            .filter(|link| link.starts_with("https://"))
    }

    pub fn applies(&self, context: &Context) -> bool {
        if self.until.is_some_and(|until| context.now >= until) {
            return false;
        }
        self.when.as_ref().is_none_or(|when| when.hold(context))
    }

    /// Title, text, commands and link, for a terminal.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("{}. {}", self.title, self.body)];
        lines.extend(self.commands.iter().flatten().map(|c| format!("  {c}")));
        if let Some(link) = self.web_link() {
            lines.push(format!("  {link}"));
        }
        lines
    }
}

/// Who sees an item or gets a flag. Every condition given must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conditions {
    pub below: Option<String>,
    pub at_least: Option<String>,
    pub tapped: Option<String>,
    pub installed_from: Option<String>,
    pub homebrew: Option<bool>,
    /// Only on these systems: "macos", "linux", "windows".
    pub os: Option<Vec<String>>,
}

impl Conditions {
    pub fn hold(&self, context: &Context) -> bool {
        if self
            .below
            .as_ref()
            .is_some_and(|below| !is_newer(below, &context.version))
        {
            return false;
        }
        if self
            .at_least
            .as_ref()
            .is_some_and(|least| is_newer(least, &context.version))
        {
            return false;
        }
        if self
            .tapped
            .as_ref()
            .is_some_and(|tap| !context.taps.contains(tap))
        {
            return false;
        }
        if self.installed_from.is_some() && self.installed_from != context.installed_from {
            return false;
        }
        if self
            .homebrew
            .is_some_and(|homebrew| homebrew != context.homebrew)
        {
            return false;
        }
        if self
            .os
            .as_ref()
            .is_some_and(|systems| !systems.iter().any(|s| s == std::env::consts::OS))
        {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Flag {
    pub on: bool,
    pub when: Option<Conditions>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Value {
    pub number: f64,
    pub when: Option<Conditions>,
}

/// What the conditions are checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub version: String,
    pub taps: HashSet<String>,
    /// The tap Homebrew installed this copy from; none when it didn't.
    pub installed_from: Option<String>,
    pub homebrew: bool,
    pub now: OffsetDateTime,
}

impl Context {
    /// This computer, for the copy of keynook at `executable`.
    pub fn current(version: &str, executable: &Path) -> Self {
        let mut context = Self {
            version: version.into(),
            taps: HashSet::new(),
            installed_from: None,
            homebrew: false,
            now: OffsetDateTime::now_utc(),
        };
        if let Some(brew) = Installation::brew_of(executable) {
            context.homebrew = true;
            if let Some(prefix) = brew.parent().and_then(Path::parent) {
                context.taps = installed_taps(prefix);
            }
            // <prefix>/Cellar/keynook/<version>/bin/keynook -> <prefix>/Cellar/keynook/<version>
            let real = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_owned());
            if let Some(keg) = real.parent().and_then(Path::parent)
                && let Ok(data) = std::fs::read(keg.join("INSTALL_RECEIPT.json"))
            {
                context.installed_from = tap_in_receipt(&data);
            }
        }
        context
    }
}

impl RemoteConfig {
    /// Whether this file is Keynook's. Files from before they named their app count, with no
    /// number to go by.
    fn is_ours(&self) -> bool {
        match &self.app {
            Some(app) => app == "keynook",
            None => self.serial == 0,
        }
    }

    pub fn items_for(&self, context: &Context, placement: Option<Placement>) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|item| placement.is_none_or(|p| item.placement == p) && item.applies(context))
            .collect()
    }

    pub fn flag(&self, name: &str, fallback: bool, context: &Context) -> bool {
        match self.flags.get(name) {
            Some(flag) if flag.when.as_ref().is_none_or(|w| w.hold(context)) => flag.on,
            _ => fallback,
        }
    }

    pub fn value(&self, name: &str, fallback: f64, context: &Context) -> f64 {
        match self.values.get(name) {
            Some(value) if value.when.as_ref().is_none_or(|w| w.hold(context)) => value.number,
            _ => fallback,
        }
    }
}

pub const FEED_URL: &str = "https://raw.githubusercontent.com/tyldra/keynook/feed/app.json";
pub const SIGNATURE_URL: &str =
    "https://raw.githubusercontent.com/tyldra/keynook/feed/app.json.sig";
/// The Ed25519 key the file is signed with, raw and base64. Its private half stays with the
/// maintainer (scripts/remote-config.swift) and in the release environment.
pub const PUBLIC_KEY: &str = "jusA1wLM8uN1Z3bAOo5xEKMrNEuS3vtEXqr9LCXBih0=";

/// The key to check with. A debug build takes another from KEYNOOK_TEST_FEED_KEY, for the tests of
/// updating; a release build has only its own.
pub fn public_key() -> String {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("KEYNOOK_TEST_FEED_KEY") {
        return key;
    }
    PUBLIC_KEY.into()
}

/// The file's contents when `signature` (base64 text) is `key`'s signature of exactly these
/// bytes and the file is Keynook's; none otherwise.
pub fn verify(data: &[u8], signature: &[u8], key: &str) -> Option<RemoteConfig> {
    let key: [u8; 32] = STANDARD.decode(key).ok()?.try_into().ok()?;
    let key = VerifyingKey::from_bytes(&key).ok()?;
    let text = std::str::from_utf8(signature).ok()?.trim();
    let signature: [u8; 64] = STANDARD.decode(text).ok()?.try_into().ok()?;
    key.verify(data, &Signature::from_bytes(&signature)).ok()?;
    serde_json::from_slice(data)
        .ok()
        .filter(RemoteConfig::is_ours)
}

/// The last copy whose signature checked out, checked again since the file could have changed.
pub fn cached(directory: &Path) -> Option<RemoteConfig> {
    let folder = directory.join("remote");
    let data = std::fs::read(folder.join("app.json")).ok()?;
    let signature = std::fs::read(folder.join("app.json.sig")).ok()?;
    verify(&data, &signature, &public_key())
}

/// Keeps a verified copy, readable only by its owner, unless the one kept has a higher serial.
pub fn keep(data: &[u8], signature: &[u8], directory: &Path) -> Result<()> {
    let Some(new) = verify(data, signature, &public_key()) else {
        return Ok(());
    };
    if cached(directory).is_some_and(|kept| kept.serial > new.serial) {
        return Ok(());
    }
    save(data, signature, directory)
}

fn save(data: &[u8], signature: &[u8], directory: &Path) -> Result<()> {
    let folder = directory.join("remote");
    let failed =
        |e: std::io::Error| crate::KeynookError::new(format!("Couldn't save the news: {e}"));
    make_private_directory(&folder).map_err(failed)?;
    write_private(&folder.join("app.json"), data).map_err(failed)?;
    write_private(&folder.join("app.json.sig"), signature).map_err(failed)
}

/// The taps of the Homebrew at `prefix`, like "tyldra/tools".
pub fn installed_taps(prefix: &Path) -> HashSet<String> {
    let mut taps = HashSet::new();
    // Apple silicon keeps the taps under the prefix; Intel and Linux under <prefix>/Homebrew.
    for root in [
        prefix.join("Library/Taps"),
        prefix.join("Homebrew/Library/Taps"),
    ] {
        let Ok(users) = std::fs::read_dir(&root) else {
            continue;
        };
        for user in users.flatten() {
            let Ok(repositories) = std::fs::read_dir(user.path()) else {
                continue;
            };
            for repository in repositories.flatten() {
                let name = repository.file_name().to_string_lossy().into_owned();
                if let Some(tap) = name.strip_prefix("homebrew-") {
                    taps.insert(format!("{}/{tap}", user.file_name().to_string_lossy()));
                }
            }
        }
    }
    taps
}

/// `source.tap` of a Homebrew install receipt.
pub fn tap_in_receipt(data: &[u8]) -> Option<String> {
    let receipt: serde_json::Value = serde_json::from_slice(data).ok()?;
    receipt
        .get("source")?
        .get("tap")?
        .as_str()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(version: &str) -> Context {
        Context {
            version: version.into(),
            taps: HashSet::from(["tyldra/tools".into()]),
            installed_from: Some("tyldra/tools".into()),
            homebrew: true,
            now: parse_rfc3339("2026-11-29T00:00:00Z").unwrap(),
        }
    }

    #[test]
    fn the_repositorys_own_feed_verifies_and_a_changed_byte_does_not() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../feed");
        let data = std::fs::read(root.join("app.json")).unwrap();
        let signature = std::fs::read(root.join("app.json.sig")).unwrap();
        assert!(verify(&data, &signature, PUBLIC_KEY).is_some());
        let mut changed = data.clone();
        changed.push(b' ');
        assert!(verify(&changed, &signature, PUBLIC_KEY).is_none());
    }

    #[test]
    fn a_file_for_another_app_is_not_keynooks() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let public = STANDARD.encode(key.verifying_key().as_bytes());
        let accepted = |text: &str| {
            use ed25519_dalek::Signer;
            let signature = STANDARD.encode(key.sign(text.as_bytes()).to_bytes());
            verify(text.as_bytes(), signature.as_bytes(), &public).is_some()
        };
        assert!(accepted(r#"{"serial":4,"app":"keynook","items":[]}"#));
        assert!(!accepted(r#"{"serial":4,"app":"chargectl","items":[]}"#));
        assert!(!accepted(r#"{"serial":4,"items":[]}"#));
        assert!(accepted(r#"{"items":[]}"#));
    }

    #[test]
    fn a_release_is_listed_with_its_archives() {
        let config: RemoteConfig = serde_json::from_str(
            r#"{"items":[],"release":{"version":"0.10.0","sha256":{"keynook-0.10.0-macos.tar.gz":"ab"}}}"#,
        )
        .unwrap();
        let release = config.release.unwrap();
        assert_eq!(release.version, "0.10.0");
        assert_eq!(release.sha256["keynook-0.10.0-macos.tar.gz"], "ab");
        let without: RemoteConfig = serde_json::from_str(r#"{"items":[]}"#).unwrap();
        assert!(without.release.is_none());
    }

    #[test]
    fn conditions_pick_who_sees_an_item() {
        let config: RemoteConfig = serde_json::from_str(
            r#"{"items":[
              {"id":"old","placement":"prompt","title":"T","body":"B","when":{"below":"0.7.0"}},
              {"id":"now","placement":"banner","title":"T","body":"B","commands":["keynook x"],"link":"https://x","until":"2027-01-01T00:00:00Z"},
              {"id":"gone","placement":"prompt","title":"T","body":"B","until":"2026-01-01T00:00:00Z"},
              {"id":"tap","placement":"prompt","title":"T","body":"B","when":{"tapped":"other/tap"}}
            ],"flags":{"f":{"on":true,"when":{"atLeast":"0.8.0"}}},"values":{"v":{"number":3}}}"#,
        )
        .unwrap();
        let ids = |c: &Context, p| {
            config
                .items_for(c, p)
                .iter()
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&context("0.6.0"), None), ["old", "now"]);
        assert_eq!(
            ids(&context("0.7.0"), Some(Placement::Prompt)),
            Vec::<String>::new()
        );
        assert_eq!(
            config.items[1].lines(),
            ["T. B", "  keynook x", "  https://x"]
        );
        assert!(
            !config.flag("f", false, &context("0.7.0"))
                && config.flag("f", false, &context("0.8.0"))
        );
        assert_eq!(config.value("v", 1.0, &context("0.7.0")), 3.0);
    }
}
