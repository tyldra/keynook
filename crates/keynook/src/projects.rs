//! The project here: what it reads, which keys fill it, and approval for it.

use keynook_core::needs::Source;
use keynook_core::settings::UNTIL_REVOKED;
use keynook_core::{Access, KeynookError};
use serde::Serialize;
use time::OffsetDateTime;

use crate::context::{Context, key_name};
use crate::run::NO_ACCESS;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Show the project here: the names it reads, the key that fills each, and whether it may
/// read them now.
#[derive(clap::Args, Debug)]
pub struct Status {
    /// As JSON, for scripts and agents. Never holds a value.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct StatusJson {
    project: String,
    root: String,
    approval: bool,
    granted_until: Option<String>,
    needs: Vec<NeedJson>,
}

#[derive(Serialize)]
struct NeedJson {
    name: String,
    key: String,
    present: bool,
    secret: bool,
    from: String,
}

impl Status {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let plan = context.keynook.plan(&project)?;
        let settings = context.keynook.settings();
        let until = context
            .keynook
            .grants()
            .active(&project.id, OffsetDateTime::now_utc());
        if self.json {
            let json = StatusJson {
                project: project.name(),
                root: project.root.display().to_string(),
                approval: settings.approval,
                granted_until: until.map(keynook_core::updates::rfc3339),
                needs: plan
                    .needs
                    .iter()
                    .map(|n| NeedJson {
                        name: n.need.name.to_string(),
                        key: n.need.key.to_string(),
                        present: n.present,
                        secret: n.need.looks_secret(),
                        from: source(&n.need.source),
                    })
                    .collect(),
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&json).unwrap_or_default()
            );
            return Ok(());
        }
        println!(
            "{}  {}",
            terminal::out(&project.name(), Style::Bold),
            terminal::out(&context.display(&project.root), Style::Dim)
        );
        let access = if !settings.approval {
            "approval off".to_owned()
        } else if let Some(until) = until {
            let now = OffsetDateTime::now_utc();
            if keynook_core::approval::is_until_revoked(until, now) {
                "approved until you revoke it".to_owned()
            } else {
                let minutes = ((until - now).whole_seconds() + 59) / 60;
                format!("approved for {minutes} more min")
            }
        } else {
            "asks before the next run".to_owned()
        };
        println!("{}", terminal::out(&access, Style::Dim));
        println!();
        let shown: Vec<_> = plan
            .needs
            .iter()
            .filter(|n| n.present || n.need.looks_secret())
            .collect();
        if shown.is_empty() {
            println!("No keys needed here. Add a name with: keynook need NAME");
            return Ok(());
        }
        let width = shown
            .iter()
            .map(|n| n.need.name.as_str().len())
            .max()
            .unwrap_or(0);
        for state in &shown {
            let need = &state.need;
            let mark = if state.present {
                terminal::out("●", Style::Green)
            } else {
                terminal::out("○", Style::Yellow)
            };
            let mut detail = if state.present {
                String::new()
            } else {
                "missing".to_owned()
            };
            if need.key != need.name {
                detail = format!(
                    "from {}{}",
                    need.key,
                    if state.present { "" } else { ", missing" }
                );
            }
            println!(
                "{mark} {:<width$}  {}",
                need.name.as_str(),
                terminal::out(&detail, Style::Dim)
            );
        }
        let settings_like = plan.needs.len() - shown.len();
        if settings_like > 0 {
            println!();
            terminal::dim(&if settings_like == 1 {
                "1 other name looks like a setting, not a key; Keynook leaves it alone.".to_owned()
            } else {
                format!(
                    "{settings_like} other names look like settings, not keys; Keynook leaves them alone."
                )
            });
        }
        Ok(())
    }
}

fn source(source: &Source) -> String {
    match source {
        Source::File(file) => (*file).to_owned(),
        Source::Added => "keynook need".into(),
    }
}

/// Add a name the project here reads, or take one out.
#[derive(clap::Args, Debug)]
pub struct NeedCommand {
    name: String,
    /// Take the name out instead.
    #[arg(long)]
    remove: bool,
}

impl NeedCommand {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let name = key_name(&self.name)?;
        context.keynook.need(&project, &name, !self.remove)?;
        if self.remove {
            terminal::say(&format!("{} no longer gets {name}.", project.name()));
        } else {
            terminal::say(&format!("{} gets {name} from now on.", project.name()));
        }
        Ok(())
    }
}

/// Fill a name in the project here from another key, such as OPENAI_API_KEY from
/// OPENAI_API_KEY_WORK. The same name twice goes back to the key of that name.
#[derive(clap::Args, Debug)]
pub struct Use {
    name: String,
    key: String,
}

impl Use {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let (name, key) = (key_name(&self.name)?, key_name(&self.key)?);
        if context.keynook.value(&key)?.is_none() {
            return Err(KeynookError::with_hint(
                format!("There's no {key} in the {}.", context.keynook.store_name),
                format!("Add it with: keynook add {key}"),
            )
            .into());
        }
        context.keynook.bind(&project, &name, &key)?;
        if name == key {
            terminal::say(&format!("{name} comes from {name} in {}.", project.name()));
        } else {
            terminal::say(&format!("{name} comes from {key} in {}.", project.name()));
        }
        Ok(())
    }
}

/// Approve the project here for a while, so commands run without asking. Useful before
/// handing work to an agent.
#[derive(clap::Args, Debug)]
pub struct Allow {
    /// How long: 30m, 2h, 1h30m, or never to keep it until you revoke it. The default is
    /// the length in settings.
    #[arg(long = "for", value_name = "DURATION", value_parser = parse_duration)]
    duration: Option<u32>,
}

impl Allow {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let plan = context.keynook.plan(&project)?;
        let minutes = self
            .duration
            .unwrap_or_else(|| context.keynook.settings().grant_minutes);
        match context
            .keynook
            .allow(&plan, minutes, OffsetDateTime::now_utc())
        {
            Access::Granted(None) => {
                terminal::say(
                    "Approval is off, so commands here never ask. Turn it on: keynook settings approval on",
                );
                Ok(())
            }
            Access::Granted(Some(_)) => {
                terminal::say(&format!(
                    "{} may read its keys {}.",
                    project.name(),
                    keynook_core::approval::lasting(minutes)
                ));
                Ok(())
            }
            Access::Denied => {
                terminal::say("Not approved.");
                Err(Failure::Exit(NO_ACCESS))
            }
            Access::Unavailable(reason) => {
                Err(KeynookError::new(format!("Couldn't ask for approval: {reason}.")).into())
            }
        }
    }
}

/// End the approval for the project here, or for every project.
#[derive(clap::Args, Debug)]
pub struct Revoke {
    /// Every project.
    #[arg(long)]
    all: bool,
}

impl Revoke {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let now = OffsetDateTime::now_utc();
        let ended = if self.all {
            context.keynook.grants().revoke(None, now)?
        } else {
            let project = context.project_here()?;
            context.keynook.grants().revoke(Some(&project.id), now)?
        };
        terminal::say(match ended {
            0 => "Nothing was approved.",
            1 => "Ended the approval; the next run asks again.",
            _ => "Ended every approval; each project asks again.",
        });
        Ok(())
    }
}

/// "30m", "2h", "1h30m" or a plain number of minutes.
pub fn parse_duration(text: &str) -> Result<u32, String> {
    let bad = || format!("{text} isn't a length like 30m, 2h, 1h30m or never");
    if matches!(text, "never" | "forever") {
        return Ok(UNTIL_REVOKED);
    }
    if let Ok(minutes) = text.parse::<u32>() {
        return (1..=1440)
            .contains(&minutes)
            .then_some(minutes)
            .ok_or_else(bad);
    }
    let mut total = 0u32;
    let mut number = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() {
            number.push(character);
            continue;
        }
        let value: u32 = number.parse().map_err(|_| bad())?;
        number.clear();
        total += match character {
            'h' => value * 60,
            'm' => value,
            _ => return Err(bad()),
        };
    }
    if !number.is_empty() || total == 0 || total > 1440 {
        return Err(bad());
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("30m"), Ok(30));
        assert_eq!(parse_duration("2h"), Ok(120));
        assert_eq!(parse_duration("1h30m"), Ok(90));
        assert_eq!(parse_duration("45"), Ok(45));
        assert_eq!(parse_duration("never"), Ok(UNTIL_REVOKED));
        assert!(parse_duration("2d").is_err());
        assert!(parse_duration("0").is_err());
        assert!(parse_duration("25h").is_err());
    }
}
