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
    /// What a profile of the project (dev, qa, prod...) would give, instead of its default.
    #[arg(long, value_name = "PROFILE")]
    profile: Option<String>,
}

#[derive(Serialize)]
struct StatusJson {
    /// This copy of Keynook's version.
    version: &'static str,
    project: String,
    root: String,
    approval: bool,
    granted_until: Option<String>,
    /// The profile these needs are for: the one asked for, or else the default.
    #[serde(rename = "profile")]
    environment: Option<String>,
    /// What plain keynook run and the project's shells use.
    default_profile: Option<String>,
    #[serde(rename = "profiles")]
    environments: Vec<String>,
    /// Whether shells inside it load its keys.
    shell: bool,
    /// The .env files Keynook serves in it (`keynook env-file on`); empty when off.
    env_files: Vec<String>,
    needs: Vec<NeedJson>,
}

#[derive(Serialize)]
struct NeedJson {
    name: String,
    key: String,
    present: bool,
    secret: bool,
    from: String,
    /// Filled from the profile rather than your own key.
    #[serde(rename = "in_profile")]
    in_environment: bool,
    /// For a missing key, the command that adds it where it belongs.
    #[serde(skip_serializing_if = "Option::is_none")]
    add_with: Option<String>,
}

impl Status {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let wanted = crate::context::env_name(self.profile.as_ref())?;
        let plan = context.keynook.plan_in(&project, wanted.as_ref())?;
        let settings = context.keynook.settings();
        let until = context
            .keynook
            .grants()
            .active(&project.id, OffsetDateTime::now_utc());
        if self.json {
            let json = StatusJson {
                version: env!("CARGO_PKG_VERSION"),
                default_profile: plan.entry.current_environment().map(|e| e.to_string()),
                project: project.name(),
                root: project.root.display().to_string(),
                approval: settings.approval,
                granted_until: until.map(keynook_core::updates::rfc3339),
                environment: plan.environment.as_ref().map(ToString::to_string),
                environments: plan
                    .entry
                    .environments
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
                shell: plan.entry.shell,
                env_files: served_files(&project.root, &plan.entry),
                needs: plan
                    .needs
                    .iter()
                    .map(|n| NeedJson {
                        name: n.need.name.to_string(),
                        key: n.need.key.to_string(),
                        present: n.present,
                        secret: n.is_key(),
                        from: source(&n.need.source),
                        in_environment: n.in_environment,
                        add_with: (!n.present && n.is_key()).then(|| plan.add_command(n)),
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
        if let Some(environment) = &plan.environment {
            let others: Vec<String> = plan
                .entry
                .environments
                .iter()
                .filter(|e| *e != environment)
                .map(ToString::to_string)
                .collect();
            let protected = if environment.is_protected() {
                ", asks every time"
            } else {
                ""
            };
            let default = plan.entry.current_environment();
            let rest = match default {
                Some(default) if default != *environment => format!("  (the default is {default})"),
                _ if others.is_empty() => String::new(),
                _ => format!("  (also {})", others.join(", ")),
            };
            println!(
                "{}",
                terminal::out(
                    &format!("profile {environment}{protected}{rest}"),
                    Style::Dim
                )
            );
        }
        if plan.entry.shell {
            println!(
                "{}",
                terminal::out("shells here load these keys", Style::Dim)
            );
        }
        if plan.entry.files {
            let files = served_files(&project.root, &plan.entry);
            println!(
                "{}",
                terminal::out(&format!("served as {}", files.join(" ")), Style::Dim)
            );
        }
        println!();
        let shown: Vec<_> = plan
            .needs
            .iter()
            .filter(|n| n.present || n.is_key())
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
            let mut detail = match &plan.environment {
                _ if state.present => String::new(),
                Some(environment) if state.in_other_profile => format!("missing in {environment}"),
                _ => "missing".to_owned(),
            };
            if state.in_environment {
                detail = format!(
                    "from {}",
                    plan.environment
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default()
                );
            } else if need.key != need.name {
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

/// The .env files Keynook serves in a project, leaving out real files it leaves alone.
fn served_files(
    root: &std::path::Path,
    entry: &keynook_core::project::ProjectEntry,
) -> Vec<String> {
    if !entry.files {
        return Vec::new();
    }
    let kept = keynook_core::env_files::real_files(root, entry);
    keynook_core::env_files::files(entry)
        .into_iter()
        .map(|(file, _)| file)
        .filter(|file| !kept.contains(file))
        .collect()
}

fn source(source: &Source) -> String {
    match source {
        Source::File(file) => (*file).to_owned(),
        Source::Added => "keynook need".into(),
        Source::Environment => "profile".into(),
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

/// Load the project here's keys in your shells while you're inside its folder.
///
/// on: a shell that enters the project gets its keys, from its default profile, and
/// loses them when it leaves, so the project's own commands (npm run dev and the like) need
/// no keynook in front. New terminals pick it up. Programs started there, coding agents
/// included, can read those keys, as with any variable. off: stops it. Without on or off,
/// says whether it's on.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct ShellCommand {
    #[arg(value_parser = ["on", "off"])]
    state: Option<String>,
}

impl ShellCommand {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let entry = context.keynook.projects().load(&project)?;
        let Some(state) = &self.state else {
            terminal::say(&if entry.shell {
                format!("Shells inside {} load its keys.", project.name())
            } else {
                format!(
                    "Shells inside {} don't load its keys. Turn it on with: keynook shell on",
                    project.name()
                )
            });
            return Ok(());
        };
        let on = state == "on";
        if on && !entry.shell {
            context.confirm_person(&format!("load {}'s keys in its shells", project.name()))?;
        }
        context.keynook.set_shell(&project, on)?;
        let applied = crate::share::sync_blocks(&context);
        if on {
            terminal::say(&format!(
                "Shells inside {} now load its keys, and drop them on leaving. New terminals get it; in this one, open a new tab.",
                project.name()
            ));
        } else {
            terminal::say(&format!(
                "Shells inside {} no longer load its keys. Open shells drop them at the next prompt.",
                project.name()
            ));
        }
        crate::share::report(&applied)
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
