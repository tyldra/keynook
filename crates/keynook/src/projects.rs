//! The project here: what it reads and which keys fill it.

use keynook_core::KeynookError;
use keynook_core::needs::Source;
use serde::Serialize;

use crate::Outcome;
use crate::context::{Context, key_name};
use crate::terminal::{self, Style};

/// Show the project here: the names it reads and the key that fills each.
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
        if self.json {
            let json = StatusJson {
                version: env!("CARGO_PKG_VERSION"),
                default_profile: plan.entry.current_environment().map(|e| e.to_string()),
                project: project.name(),
                root: project.root.display().to_string(),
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
        if let Some(environment) = &plan.environment {
            let others: Vec<String> = plan
                .entry
                .environments
                .iter()
                .filter(|e| *e != environment)
                .map(ToString::to_string)
                .collect();
            let default = plan.entry.current_environment();
            let rest = match default {
                Some(default) if default != *environment => format!("  (the default is {default})"),
                _ if others.is_empty() => String::new(),
                _ => format!("  (also {})", others.join(", ")),
            };
            println!(
                "{}",
                terminal::out(&format!("profile {environment}{rest}"), Style::Dim)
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
