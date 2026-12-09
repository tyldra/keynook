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
