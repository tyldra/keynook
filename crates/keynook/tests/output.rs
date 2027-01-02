//! What happens when whoever reads the output has gone, as with `keynook list | head -1`.

use std::process::{Command, Stdio};

#[test]
fn a_closed_pipe_ends_no_command_in_a_panic() {
    // Neither command opens the store or writes a file.
    for arguments in [&["--version"][..], &["completions", "zsh"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_keynook"))
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {said}");
        assert_eq!(said, "", "{arguments:?}");
    }
}
