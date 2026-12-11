//! `keynook settings`: masking and the clipboard.

use keynook_core::KeynookError;

use crate::context::Context;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Show or change a setting.
///
///   keynook settings                    every setting
///   keynook settings mask off           show values in keynook run's output
///   keynook settings clipboard 30       seconds until a copied value is cleared
///   keynook settings --json             every setting, for scripts and agents
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct SettingsCommand {
    name: Option<String>,
    value: Option<String>,
    /// Every setting as JSON, for scripts and agents.
    #[arg(long, conflicts_with = "name")]
    json: bool,
}

fn switch(value: &str) -> Result<bool, Failure> {
    match value {
        "on" | "yes" | "true" => Ok(true),
        "off" | "no" | "false" => Ok(false),
        other => Err(Failure::usage(format!("{other} isn't on or off."))),
    }
}

impl SettingsCommand {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let file = context.keynook.settings_file();
        let mut settings = file.load();
        if self.json {
            let json = serde_json::json!({
                "mask": settings.mask,
                "clipboard_seconds": settings.clipboard_seconds,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&json).unwrap_or_default()
            );
            return Ok(());
        }
        let Some(name) = &self.name else {
            let row = |name: &str, value: String| {
                println!("{name:<14} {value}");
            };
            row("mask", on_off(settings.mask));
            row(
                "clipboard",
                format!("{} seconds", settings.clipboard_seconds),
            );
            terminal::dim("Change one: keynook settings NAME VALUE");
            return Ok(());
        };
        let Some(value) = &self.value else {
            return Err(Failure::usage(format!(
                "Give a value: keynook settings {name} VALUE"
            )));
        };
        match name.as_str() {
            "mask" => settings.mask = switch(value)?,
            "clipboard" => {
                settings.clipboard_seconds = value
                    .parse::<u32>()
                    .ok()
                    .filter(|s| (5..=600).contains(s))
                    .ok_or_else(|| Failure::usage("Give seconds from 5 to 600."))?;
            }
            other => {
                return Err(KeynookError::with_hint(
                    format!("There's no setting called {other}."),
                    "Settings: mask, clipboard",
                )
                .into());
            }
        }
        file.save(&settings)?;
        terminal::say(&terminal::styled(
            "Saved.",
            Style::Green,
            terminal::Stream::Err,
        ));
        Ok(())
    }
}

fn on_off(on: bool) -> String {
    if on { "on".into() } else { "off".into() }
}
