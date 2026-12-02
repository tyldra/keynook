//! Updating a copy of keynook that replaces itself, from start to end: a temporary folder holds the
//! program, its settings and a stand-in for curl that serves a release and a remote config signed
//! with a test key. The program under test is a debug build, the only kind that takes one.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use keynook_core::updates::{SCRIPT_RECEIPT, UpdateStore, archive_name};
use sha2::{Digest, Sha256};

const NEWER: &str = "99.0.0";

/// As curl, it prints the file named like the address's last part, and fails without one.
/// As keynook, it prints a version.
const STAND_IN: &str = r#"
fn main() {
    let program = std::env::current_exe().unwrap();
    if program.file_stem().unwrap() != "curl" {
        return println!("{}", env!("STAND_IN_VERSION"));
    }
    let address = std::env::args().next_back().unwrap();
    let served = std::path::PathBuf::from(std::env::var_os("SERVED").unwrap());
    match std::fs::read(served.join(address.rsplit('/').next().unwrap())) {
        Ok(data) => std::io::Write::write_all(&mut std::io::stdout(), &data).unwrap(),
        Err(_) => std::process::exit(22),
    }
}
"#;

fn program_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn build(folder: &Path, version: &str) -> PathBuf {
    let source = folder.join("stand_in.rs");
    std::fs::write(&source, STAND_IN).unwrap();
    let program = folder.join(program_name(&format!("stand-in-{version}")));
    let status = Command::new("rustc")
        .args(["--edition", "2024", "-o"])
        .arg(&program)
        .arg(&source)
        .env("STAND_IN_VERSION", version)
        .status()
        .unwrap();
    assert!(status.success());
    program
}

struct Fixture {
    _root: tempfile::TempDir,
    root: PathBuf,
    program: PathBuf,
    key: SigningKey,
}

impl Fixture {
    /// keynook in a folder of its own, and a release whose archive holds a keynook that says
    /// `inside`, signed for updates.
    fn with_release(inside: &str) -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temporary.path()).unwrap();
        for folder in ["bin", "settings", "served", "path", "archive"] {
            std::fs::create_dir(root.join(folder)).unwrap();
        }
        let program = root.join("bin").join(program_name("keynook"));
        std::fs::copy(env!("CARGO_BIN_EXE_keynook"), &program).unwrap();
        let stand_in = build(&root, inside);
        // Windows looks for curl.exe beside the program first, other systems on PATH.
        let curl = if cfg!(windows) { "bin" } else { "path" };
        std::fs::copy(&stand_in, root.join(curl).join(program_name("curl"))).unwrap();

        let archive = root.join("served").join(archive_name(NEWER));
        let packed = root.join("archive").join(program_name("keynook"));
        std::fs::copy(&stand_in, &packed).unwrap();
        if cfg!(target_os = "macos") {
            let identifier = ["--identifier", "com.tyldra.keynook"];
            let status = Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .args(identifier)
                .arg(&packed)
                .status()
                .unwrap();
            assert!(status.success());
        }
        // Windows' own tar, which writes a zip file by its name.
        let tar = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SYSTEMROOT").unwrap()).join("System32/tar.exe")
        } else {
            "tar".into()
        };
        let kind = if cfg!(windows) { "-acf" } else { "-czf" };
        let status = Command::new(tar)
            .arg(kind)
            .arg(plain(&archive))
            .arg("-C")
            .arg(plain(&root.join("archive")))
            .arg(program_name("keynook"))
            .status()
            .unwrap();
        assert!(status.success());

        let name = archive_name(NEWER);
        let latest = format!(
            r#"{{"tag_name":"v{NEWER}","assets":[{{"name":"{name}","browser_download_url":"https://github.com/tyldra/keynook/{name}"}}]}}"#
        );
        std::fs::write(root.join("served/latest"), latest).unwrap();
        let fixture = Self {
            _root: temporary,
            root,
            program,
            key: SigningKey::from_bytes(&[7; 32]),
        };
        let sha256 = Sha256::digest(std::fs::read(archive).unwrap())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        fixture.sign(NEWER, &sha256, &fixture.key);
        fixture
    }

    fn sign(&self, version: &str, sha256: &str, key: &SigningKey) {
        let name = archive_name(version);
        self.serve_feed(
            &format!(
                r#"{{"items":[],"release":{{"version":"{version}","sha256":{{"{name}":"{sha256}"}}}}}}"#
            ),
            key,
        );
    }

    fn serve_feed(&self, feed: &str, key: &SigningKey) {
        let signature = STANDARD.encode(key.sign(feed.as_bytes()).to_bytes());
        std::fs::write(self.root.join("served/app.json"), feed).unwrap();
        std::fs::write(self.root.join("served/app.json.sig"), signature).unwrap();
    }

    /// As the install script leaves it.
    fn write_receipt(&self) {
        let path = format!("{}\n", plain(&self.program).display());
        std::fs::write(self.root.join("settings").join(SCRIPT_RECEIPT), path).unwrap();
    }

    fn keynook(&self, arguments: &[&str]) -> Output {
        let mut path = vec![self.root.join("path")];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let public = STANDARD.encode(self.key.verifying_key().to_bytes());
        Command::new(plain(&self.program))
            .args(arguments)
            .env("KEYNOOK_CONFIG_DIR", plain(&self.root.join("settings")))
            .env("KEYNOOK_SERVICE_PREFIX", "keynook-update-test")
            .env("KEYNOOK_TEST_FEED_KEY", public)
            .env("SERVED", self.root.join("served"))
            .env("PATH", std::env::join_paths(path).unwrap())
            .output()
            .unwrap()
    }

    /// What `keynook update` says, and whether it succeeded.
    fn update(&self) -> (bool, String) {
        let output = self.keynook(&["update"]);
        let said = [output.stdout, output.stderr].concat();
        (
            output.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }

    fn is_replaced(&self) -> bool {
        let left = std::fs::read_dir(self.root.join("bin"))
            .unwrap()
            .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
            .any(|name| name.starts_with(".keynook-update"));
        assert!(!left, "the update left its download");
        let before = std::fs::read(env!("CARGO_BIN_EXE_keynook")).unwrap();
        std::fs::read(&self.program).unwrap() != before
    }

    fn refuses(&self, because: &str) {
        let (succeeded, said) = self.update();
        assert!(!succeeded, "{said}");
        assert!(said.contains(because), "{said}");
        assert!(!self.is_replaced());
        assert!(self.program.exists());
    }

    fn says_newer(&self) -> bool {
        let output = Command::new(plain(&self.program))
            .arg("--version")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim() == NEWER
    }
}

/// Without Windows' `\\?\` prefix, which its tools don't take.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .map_or(path.into(), PathBuf::from)
}

#[test]
fn keynook_update_replaces_a_copy_from_the_install_script_or_by_hand() {
    for receipt in [true, false] {
        let fixture = Fixture::with_release(NEWER);
        if receipt {
            fixture.write_receipt();
        }
        let (succeeded, said) = fixture.update();
        assert!(succeeded, "{said}");
        assert!(said.contains("Updated Keynook to 99.0.0."), "{said}");
        assert!(fixture.is_replaced());
        assert!(fixture.says_newer());
    }
}

#[test]
fn nothing_changes_when_the_download_is_wrong() {
    let fixture = Fixture::with_release(NEWER);
    fixture.write_receipt();
    fixture.sign(NEWER, &"0".repeat(64), &fixture.key);
    fixture.refuses("doesn't match its signed checksum");

    // Signed by someone else: as good as not signed.
    fixture.sign(NEWER, &"0".repeat(64), &SigningKey::from_bytes(&[8; 32]));
    std::fs::remove_dir_all(fixture.root.join("settings/remote")).unwrap();
    fixture.refuses("haven't signed it for updates yet");

    // Only an older release is signed.
    fixture.sign("98.0.0", &"0".repeat(64), &fixture.key);
    fixture.refuses("haven't signed it for updates yet");

    std::fs::remove_file(fixture.root.join("served/latest")).unwrap();
    fixture.refuses("Couldn't reach GitHub");

    // Signed, but not the version it says.
    let fixture = Fixture::with_release("98.0.0");
    fixture.write_receipt();
    fixture.refuses("isn't Keynook 99.0.0");
}

#[test]
fn an_older_signed_file_served_again_changes_nothing() {
    let fixture = Fixture::with_release(NEWER);
    fixture.write_receipt();
    let release = std::fs::read_to_string(fixture.root.join("served/app.json")).unwrap();
    let numbered = |serial: u32, app: &str| {
        release.replacen('{', &format!(r#"{{"serial":{serial},"app":"{app}","#), 1)
    };

    // The release was signed as number 4 and taken back as number 5.
    fixture.serve_feed(r#"{"serial":5,"app":"keynook","items":[]}"#, &fixture.key);
    fixture.refuses("haven't signed it for updates yet");
    for replayed in [
        release.clone(),
        numbered(4, "keynook"),
        numbered(9, "chargectl"),
    ] {
        fixture.serve_feed(&replayed, &fixture.key);
        fixture.refuses("haven't signed it for updates yet");
    }

    fixture.serve_feed(&numbered(6, "keynook"), &fixture.key);
    let (succeeded, said) = fixture.update();
    assert!(succeeded, "{said}");
    assert!(fixture.says_newer());
}

#[test]
fn only_the_install_scripts_copy_updates_by_itself() {
    let fixture = Fixture::with_release(NEWER);
    let store = UpdateStore::new(&fixture.root.join("settings"));
    let check = || assert!(fixture.keynook(&["__check-updates"]).status.success());

    check();
    assert!(!fixture.is_replaced(), "a copy without a receipt updated");
    assert_eq!(store.load().latest.as_deref(), Some(NEWER));

    fixture.write_receipt();
    let mut state = store.load();
    state.automatic = false;
    state.automatic_chosen = true;
    store.save(&state).unwrap();
    check();
    assert!(
        !fixture.is_replaced(),
        "it updated with automatic updates off"
    );

    state.automatic = true;
    store.save(&state).unwrap();
    let signed = std::fs::read(fixture.root.join("served/app.json")).unwrap();
    fixture.sign("98.0.0", &"0".repeat(64), &fixture.key);
    check();
    assert!(!fixture.is_replaced(), "it installed an unsigned release");

    std::fs::write(fixture.root.join("served/app.json"), &signed).unwrap();
    let signature = STANDARD.encode(fixture.key.sign(&signed).to_bytes());
    std::fs::write(fixture.root.join("served/app.json.sig"), signature).unwrap();
    check();
    assert!(fixture.is_replaced());
    assert!(fixture.says_newer());
    assert_eq!(
        store.load().updated_from.as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn a_copy_another_tool_installed_is_left_to_it() {
    let fixture = Fixture::with_release(NEWER);
    fixture.write_receipt();
    let receipt = "[v1]\n\"keynook 0.9.1 (git+https://example.com)\" = [\"keynook\"]\n";
    std::fs::write(fixture.root.join(".crates.toml"), receipt).unwrap();
    fixture.refuses("Update it with Cargo.");
}

#[cfg(unix)]
#[test]
fn homebrew_updates_by_itself_once_its_tap_has_the_signed_release() {
    use std::os::unix::fs::PermissionsExt;

    let mut fixture = Fixture::with_release(NEWER);
    let root = fixture.root.clone();
    let keg = root.join("Cellar/keynook").join(env!("CARGO_PKG_VERSION"));
    std::fs::create_dir_all(keg.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("opt/keynook/bin")).unwrap();
    std::fs::create_dir_all(root.join("tap/Formula")).unwrap();
    let program = keg.join("bin/keynook");
    std::fs::copy(&fixture.program, &program).unwrap();
    fixture.program = program;
    let receipt = |tap: &str| {
        let text = format!(r#"{{"source":{{"tap":"{tap}"}}}}"#);
        std::fs::write(keg.join("INSTALL_RECEIPT.json"), text).unwrap();
    };
    // Notes what it is asked, and "upgrades" to the stand-in.
    let brew = root.join("bin/brew");
    let script = format!(
        "#!/bin/sh\necho \"$1\" >>'{root}/asked'\ncase $1 in\n--repository) echo '{root}/tap' ;;\n\
         upgrade) cp '{root}/archive/keynook' '{root}/opt/keynook/bin/keynook' ;;\nesac\n",
        root = root.display()
    );
    std::fs::write(&brew, script).unwrap();
    std::fs::set_permissions(&brew, std::fs::Permissions::from_mode(0o755)).unwrap();
    let archive = std::fs::read(root.join("served").join(archive_name(NEWER))).unwrap();
    let sha256 = Sha256::digest(archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let formula = |version: &str, sha256: &str| {
        let address = "https://github.com/tyldra/keynook/releases/download";
        let text = format!("url \"{address}/v{version}/keynook.tar.gz\"\nsha256 \"{sha256}\"\n");
        std::fs::write(root.join("served/keynook.rb"), &text).unwrap();
        std::fs::write(root.join("tap/Formula/keynook.rb"), &text).unwrap();
    };
    let check = || {
        let _ = std::fs::remove_file(root.join("asked"));
        fixture.keynook(&["__check-updates"]);
        std::fs::read_to_string(root.join("asked")).unwrap_or_default()
    };
    let store = UpdateStore::new(&root.join("settings"));
    receipt("tyldra/tools");

    formula("0.9.1", &sha256);
    assert_eq!(check(), "", "it ran brew before the tap had the release");
    assert_eq!(store.load().manager_has.as_deref(), Some("0.9.1"));

    formula(NEWER, &"0".repeat(64));
    assert_eq!(
        check(),
        "update\n--repository\n",
        "it installed another archive"
    );

    formula(NEWER, &sha256);
    receipt("someone/else");
    assert_eq!(check(), "", "it ran brew for someone else's formula");

    receipt("tyldra/tools");
    std::fs::create_dir_all(root.join("var/homebrew/pinned/keynook")).unwrap();
    assert_eq!(check(), "", "it ran brew for a pinned version");
    std::fs::remove_dir(root.join("var/homebrew/pinned/keynook")).unwrap();
    assert_eq!(store.load().updated_from, None);

    assert_eq!(check(), "update\n--repository\nupgrade\n");
    assert_eq!(
        store.load().updated_from.as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(windows)]
#[test]
fn the_next_start_deletes_the_program_an_update_set_aside() {
    let fixture = Fixture::with_release(NEWER);
    let aside = fixture.program.with_extension("old");
    let (succeeded, said) = fixture.update();
    assert!(succeeded, "{said}");
    assert!(aside.exists());
    std::fs::copy(env!("CARGO_BIN_EXE_keynook"), &fixture.program).unwrap();
    fixture.keynook(&["update", "--check"]);
    assert!(!aside.exists());
}
