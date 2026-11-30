use std::io::Read;

use keynook_core::{KeyName, KeynookError, Publication, SecretValue};

use crate::terminal;

/// Where a new value comes from: the clipboard with --paste, a pipe, or a hidden prompt.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct ValueInput {
    /// Read the value from the clipboard instead of asking for it.
    #[arg(long)]
    pub paste: bool,
}

/// macOS terminals hand a program at most 1,024 bytes per typed line, so a longer paste into the
/// prompt arrives cut off.
const TERMINAL_LINE_LIMIT: usize = 1023;

impl ValueInput {
    pub fn read(&self, name: &KeyName) -> Result<SecretValue, KeynookError> {
        let raw = if self.paste {
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.get_text())
                .map_err(|_| KeynookError::new("The clipboard has no text."))?
        } else if !terminal::stdin_is_terminal() {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|error| {
                    KeynookError::new(format!(
                        "Couldn't read the value from standard input: {error}"
                    ))
                })?;
            text
        } else {
            let text = terminal::read_hidden(&format!("Value for {name} (hidden): "))
                .ok_or_else(|| KeynookError::new("Cancelled."))?;
            if cfg!(target_os = "macos") && text.len() >= TERMINAL_LINE_LIMIT {
                return Err(KeynookError::with_hint(
                    "The value may have been cut off: the terminal passes at most 1,024 characters per line.",
                    format!("Copy it and run: keynook set {name} --paste"),
                ));
            }
            text
        };
        SecretValue::new(raw.trim())
            .map_err(|error| KeynookError::new(format!("Nothing saved for {name}. {error}")))
    }
}

/// Tells the person what happened to the session after a change was saved.
pub fn report_publication(publication: &Publication) {
    match publication {
        Publication::Published => terminal::say(
            "Apps you open from now on get it. Apps already running keep their old copy.",
        ),
        Publication::KeptOutOfApps | Publication::NoApps => {}
        Publication::Failed(error) => {
            terminal::warn(&format!(
                "Saved, but apps won't see it yet: {}",
                error.message
            ));
            terminal::say("Retry with: keynook publish");
        }
    }
}
