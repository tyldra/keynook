//! Reading a new value: typed with the echo off, piped in, from the clipboard, or, with no one
//! at a terminal (an agent asked), from a dialog the person fills in.

use std::io::Read;
use std::process::{Command, Stdio};

use keynook_core::{KeyName, KeynookError, SecretValue};

use crate::terminal;

#[derive(clap::Args, Debug, Clone, Default)]
pub struct ValueInput {
    /// Read the value from the clipboard instead of asking for it.
    #[arg(long)]
    pub paste: bool,
}

/// macOS terminals hand a program at most 1,024 bytes per typed line, so a longer paste into
/// the prompt arrives cut off.
const TERMINAL_LINE_LIMIT: usize = 1023;

impl ValueInput {
    pub fn read(&self, name: &KeyName) -> Result<SecretValue, KeynookError> {
        let raw = if self.paste {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.get_text())
                .map_err(|_| KeynookError::new("The clipboard has no text."))?
        } else if terminal::stdin_is_terminal() {
            let text = terminal::read_hidden(&format!("{name} (hidden): "))
                .ok_or_else(|| KeynookError::new("Cancelled."))?;
            if cfg!(target_os = "macos") && text.len() >= TERMINAL_LINE_LIMIT {
                return Err(KeynookError::with_hint(
                    "The value may have been cut off: the terminal passes at most 1,024 characters per line.",
                    format!("Copy it and run: keynook set {name} --paste"),
                ));
            }
            text
        } else {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|error| {
                    KeynookError::new(format!(
                        "Couldn't read the value from standard input: {error}"
                    ))
                })?;
            if text.trim().is_empty() {
                dialog(name)?
            } else {
                text
            }
        };
        SecretValue::new(raw.trim())
            .map_err(|error| KeynookError::new(format!("Nothing saved for {name}. {error}")))
    }
}

/// Asks the person for the value in a system dialog, so an agent can ask for a key it
/// lacks without ever seeing it. The value comes back on the dialog's standard output.
fn dialog(name: &KeyName) -> Result<String, KeynookError> {
    let message = format!("Paste the value for {name}. It goes straight into your secret store.");
    let (program, arguments): (&str, Vec<String>) = if cfg!(target_os = "macos") {
        (
            "/usr/bin/osascript",
            vec![
                "-e".into(),
                format!(
                    "text returned of (display dialog \"{}\" default answer \"\" with hidden answer with title \"Keynook\" buttons {{\"Cancel\", \"Save\"}} default button \"Save\")",
                    message.replace('"', "'")
                ),
            ],
        )
    } else if cfg!(windows) {
        (
            "powershell",
            vec![
                "-NoProfile".into(),
                "-Command".into(),
                format!(
                    "$c = Get-Credential -UserName '{name}' -Message '{}'; if ($c) {{ $c.GetNetworkCredential().Password }}",
                    message.replace('\'', "''")
                ),
            ],
        )
    } else if std::env::var_os("WAYLAND_DISPLAY")
        .or_else(|| std::env::var_os("DISPLAY"))
        .is_some()
    {
        (
            "zenity",
            vec!["--password".into(), "--title=Keynook".into()],
        )
    } else {
        return Err(KeynookError::with_hint(
            "Nothing to read the value from: no terminal, no input and no desktop to ask in.",
            format!("Pipe it in, or run in a terminal: keynook add {name}"),
        ));
    };
    let output = Command::new(program)
        .args(&arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| KeynookError::new(format!("Couldn't show the dialog: {error}")))?;
    if !output.status.success() {
        return Err(KeynookError::new("Cancelled; nothing saved."));
    }
    String::from_utf8(output.stdout).map_err(|_| KeynookError::new("The value isn't text."))
}
