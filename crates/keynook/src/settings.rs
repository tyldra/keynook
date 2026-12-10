//! `keynook settings`: approval, how long it lasts, masking, the clipboard.

use keynook_core::KeynookError;
use keynook_core::approval::duration_text;
use keynook_core::settings::UNTIL_REVOKED;

use crate::context::Context;
use crate::projects::parse_duration;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Show or change a setting.
///
///   keynook settings                    every setting
///   keynook settings approval off       never ask before a project reads its keys
///   keynook settings approval on        ask with Touch ID, Windows Hello or the device password
///   keynook settings grant 1h           how long one approval lasts
///   keynook settings grant never        each project asks once, until you revoke it
///   keynook settings mask off           show values in keynook run's output
///   keynook settings file-approval off  let programs read served .env files without asking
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
            // grant_minutes 0 means each approval lasts until revoked.
            let json = serde_json::json!({
                "approval": settings.approval,
                "grant_minutes": settings.grant_minutes,
                "mask": settings.mask,
                "clipboard_seconds": settings.clipboard_seconds,
                "file_approval": settings.file_approval,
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
            row("approval", on_off(settings.approval));
            row("grant", duration_text(settings.grant_minutes));
            row("mask", on_off(settings.mask));
            row(
                "clipboard",
                format!("{} seconds", settings.clipboard_seconds),
            );
            row("file-approval", on_off(settings.file_approval));
            terminal::dim("Change one: keynook settings NAME VALUE");
            return Ok(());
        };
        let Some(value) = &self.value else {
            return Err(Failure::usage(format!(
                "Give a value: keynook settings {name} VALUE"
            )));
        };
        match name.as_str() {
            "approval" => {
                let on = switch(value)?;
                if !on && settings.approval {
                    // Only the person can turn the question off, never a program asking for keys.
                    context.confirm_person("turn approval off")?;
                }
                settings.approval = on;
            }
            "grant" => {
                let minutes = parse_duration(value).map_err(Failure::usage)?;
                if minutes == UNTIL_REVOKED && settings.grant_minutes != UNTIL_REVOKED {
                    // Approvals that never end widen access, so only the person turns them on.
                    context.confirm_person("keep each approval until you revoke it")?;
                }
                settings.grant_minutes = minutes;
            }
            "mask" => {
                let on = switch(value)?;
                if !on && settings.mask {
                    context.confirm_person("show values in command output")?;
                }
                settings.mask = on;
            }
            "file-approval" => {
                let on = switch(value)?;
                if !on && settings.file_approval {
                    context.confirm_person("let programs read served .env files without asking")?;
                }
                settings.file_approval = on;
            }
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
                    "Settings: approval, grant, mask, clipboard, file-approval",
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
