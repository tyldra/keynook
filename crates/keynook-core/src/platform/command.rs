use std::io::Write;
use std::process::{Command, Stdio};

use crate::error::{KeynookError, Result};

/// The result of a finished child process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessResult {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl ProcessResult {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).trim().to_owned()
    }
}

/// Runs the system tools Keynook drives (`security`, `launchctl`, `systemctl`, `schtasks`),
/// so tests can replace them.
pub trait CommandRunner: Send + Sync {
    fn run(
        &self,
        executable: &str,
        arguments: &[&str],
        input: Option<&[u8]>,
    ) -> Result<ProcessResult>;
}

pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(
        &self,
        executable: &str,
        arguments: &[&str],
        input: Option<&[u8]>,
    ) -> Result<ProcessResult> {
        let mut child = Command::new(executable)
            .args(arguments)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| KeynookError::new(format!("Couldn't start {executable}: {error}")))?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            // A child that exits before reading everything closes the pipe; its exit status
            // reports the failure, so the write error adds nothing.
            let _ = stdin.write_all(input);
        }
        let output = child.wait_with_output().map_err(|error| {
            KeynookError::new(format!("Couldn't read the output of {executable}: {error}"))
        })?;
        Ok(ProcessResult {
            status: output.status.code().unwrap_or(-1),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

/// A command a `ScriptedRunner` was asked to run: the program, its arguments and its input.
pub type Call = (String, Vec<String>, Option<Vec<u8>>);

/// Answers each command from a list, in order, and records what was run. For tests.
#[derive(Default)]
pub struct ScriptedRunner {
    pub answers: std::sync::Mutex<Vec<ProcessResult>>,
    pub calls: std::sync::Mutex<Vec<Call>>,
}

impl ScriptedRunner {
    pub fn new(answers: Vec<ProcessResult>) -> Self {
        Self {
            answers: std::sync::Mutex::new(answers),
            calls: Default::default(),
        }
    }
}

impl CommandRunner for ScriptedRunner {
    fn run(
        &self,
        executable: &str,
        arguments: &[&str],
        input: Option<&[u8]>,
    ) -> Result<ProcessResult> {
        self.calls.lock().expect("lock").push((
            executable.into(),
            arguments.iter().map(|a| (*a).to_owned()).collect(),
            input.map(<[u8]>::to_vec),
        ));
        let mut answers = self.answers.lock().expect("lock");
        Ok(if answers.is_empty() {
            ProcessResult::default()
        } else {
            answers.remove(0)
        })
    }
}
