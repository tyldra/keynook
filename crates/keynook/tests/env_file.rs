//! `keynook env-file -- <command>` from start to end, against a throwaway prefix and folder.
//! It needs this system's secret store to list keys, so on Linux it runs only with
//! KEYNOOK_STORE_TESTS=1, inside scripts/with-test-keyring.sh.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

fn store_reachable() -> bool {
    cfg!(target_os = "macos") || std::env::var_os("KEYNOOK_STORE_TESTS").is_some()
}

fn env_file(project: &Path, config: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_keynook"))
        .arg("env-file")
        .args(arguments)
        .current_dir(project)
        .env("KEYNOOK_CONFIG_DIR", config)
        .env("KEYNOOK_SERVICE_PREFIX", "keynook-test-env-file")
        .env("KEYNOOK_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap()
}

#[test]
fn the_pipe_is_there_while_the_command_runs_and_goes_after() {
    if !store_reachable() {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".git")).unwrap();
    let output = env_file(
        project.path(),
        config.path(),
        &[
            "--",
            "sh",
            "-c",
            "test -p .env && echo pipe; cat .env; exit 3",
        ],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.trim(),
        "pipe",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(3), "the command's own status");
    assert!(
        std::fs::symlink_metadata(project.path().join(".env")).is_err(),
        "the pipe goes with the command"
    );
    let exclude = std::fs::read_to_string(project.path().join(".git/info/exclude")).unwrap();
    assert!(exclude.lines().any(|line| line == "/.env"));
}

#[test]
fn a_real_env_file_is_left_alone_and_the_command_never_runs() {
    if !store_reachable() {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join(".env"), "A_KEY=plain\n").unwrap();
    let output = env_file(project.path(), config.path(), &["--", "touch", "ran"]);
    assert!(!output.status.success());
    assert!(!project.path().join("ran").exists());
    assert_eq!(
        std::fs::read_to_string(project.path().join(".env")).unwrap(),
        "A_KEY=plain\n"
    );
}

fn keynook(project: &Path, config: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_keynook"));
    command
        .args(arguments)
        .current_dir(project)
        .env("KEYNOOK_CONFIG_DIR", config)
        .env("KEYNOOK_SERVICE_PREFIX", "keynook-test-env-file")
        .env("KEYNOOK_NO_UPDATE_CHECK", "1");
    command
}

/// The file's text, or None when reading it hasn't ended within a few seconds.
fn read_soon(path: &Path) -> Option<String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let _ = sender.send(std::fs::read_to_string(path).ok());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .ok()
        .flatten()
}

fn is_pipe(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_fifo())
}

#[test]
fn the_server_keeps_each_profile_as_a_pipe_and_removes_them_when_it_stops() {
    if !store_reachable() {
        return;
    }
    let project = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".git")).unwrap();
    std::fs::write(project.path().join(".env"), "A_KEY=plain\n").unwrap();
    // No prompt can show in a test: let the served files be read without asking.
    for arguments in [
        &["settings", "file-approval", "off"][..],
        &["env-file", "on"],
        &["profile", "qa", "--new"],
    ] {
        let output = keynook(project.path(), config.path(), arguments)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let mut server = keynook(project.path(), config.path(), &["__serve"])
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let qa = project.path().join(".env.qa");
    for _ in 0..100 {
        if is_pipe(&qa) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(is_pipe(&qa), "the server makes .env.qa");
    for _ in 0..3 {
        assert_eq!(
            read_soon(&qa).as_deref(),
            Some(""),
            "each read ends, with the profile's (no) values"
        );
    }
    assert_eq!(
        std::fs::read_to_string(project.path().join(".env")).unwrap(),
        "A_KEY=plain\n",
        "a real file is left alone"
    );
    let exclude = std::fs::read_to_string(project.path().join(".git/info/exclude")).unwrap();
    assert!(exclude.lines().any(|line| line == "/.env.qa"));
    let stopped = Command::new("kill")
        .args(["-TERM", &server.id().to_string()])
        .status()
        .unwrap();
    assert!(stopped.success());
    server.wait().unwrap();
    assert!(!qa.exists(), "the pipe goes with the server");
    assert!(project.path().join(".env").exists());
}
