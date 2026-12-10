//! `keynook profile`: a project's profiles, such as dev, qa and prod.

use serde::Serialize;

use crate::context::{Context, env_name};
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// The project here's profiles (dev, qa, prod...), each with its own values.
///
/// Without a name, lists them with the default one marked. With one, makes it the default:
/// what keynook run, env-file and shells inside the project use when no profile is named.
/// Every profile stays usable by name: keynook run --profile NAME, or .env.NAME with
/// keynook env-file on. A name a profile doesn't hold
/// comes from your own key of that name, so keys that are the same everywhere live once.
///
/// Add values with: keynook add KEY --profile qa, or start an empty one with --new.
/// keynook profile qa --rename staging renames one, its values with it; --all lists every
/// project's. prod asks you every time its keys go out, even with approval off.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Profile {
    name: Option<String>,
    /// Delete this profile and every value in it.
    #[arg(long, requires = "name")]
    remove: bool,
    /// Make this profile, empty, without switching to it.
    #[arg(long, requires = "name", conflicts_with = "remove")]
    new: bool,
    /// Give this profile a new name; its values move with it.
    #[arg(long, value_name = "NEW", requires = "name", conflicts_with_all = ["remove", "new"])]
    rename: Option<String>,
    /// List the profiles of every project, not only the one here.
    #[arg(long, conflicts_with = "name")]
    all: bool,
    /// Don't ask before deleting.
    #[arg(long, short)]
    yes: bool,
    /// As JSON, for scripts and agents. Never holds a value.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Listed {
    project: String,
    folder: String,
    current: Option<String>,
    #[serde(rename = "profiles")]
    environments: Vec<ListedEnvironment>,
}

#[derive(Serialize)]
struct ListedEnvironment {
    name: String,
    current: bool,
    /// Asks every time its keys go out.
    protected: bool,
    keys: Vec<String>,
}

impl Profile {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if self.all {
            return self.list_all(&context);
        }
        let project = context.project_here()?;
        let Some(environment) = env_name(self.name.as_ref())? else {
            return self.list(&context, &project);
        };
        if let Some(new) = env_name(self.rename.as_ref())? {
            context
                .keynook
                .rename_environment(&project, &environment, &new)?;
            terminal::say(&format!(
                "Renamed {environment} to {new} in {}.",
                project.name()
            ));
            return Ok(());
        }
        if self.new {
            if !context.keynook.create_environment(&project, &environment)? {
                terminal::say(&format!("{} already has {environment}.", project.name()));
                return Ok(());
            }
            terminal::say(&format!(
                "Made {environment} for {}. Put keys in with: keynook add NAME --profile {environment}",
                project.name()
            ));
            return Ok(());
        }
        if self.remove {
            let keys = context.keynook.environment_keys(&project, &environment)?;
            if !self.yes {
                if !terminal::stdin_is_terminal() {
                    return Err(Failure::usage(format!(
                        "Add --yes to delete {environment} without asking."
                    )));
                }
                if !terminal::confirm(&format!(
                    "Delete {environment} and its {} values from {}? They can't be recovered.",
                    keys.len(),
                    project.name()
                )) {
                    return Err(Failure::Exit(1));
                }
            }
            let gone = context.keynook.remove_environment(&project, &environment)?;
            terminal::say(&format!(
                "Deleted {environment} and its {gone} values from {}.",
                project.name()
            ));
            return Ok(());
        }
        context.keynook.switch_environment(&project, &environment)?;
        let protected = if environment.is_protected() {
            " Its keys go out only after you approve, each time."
        } else {
            ""
        };
        terminal::say(&format!(
            "{environment} is {}'s default now: plain keynook run and its shells get it.{protected}",
            project.name()
        ));
        Ok(())
    }

    /// Every project with profiles, the one here first.
    fn list_all(&self, context: &Context) -> Outcome {
        let here = context.project_here()?;
        let mut all = Vec::new();
        for (project, entry) in context.keynook.profile_projects(Some(&here))? {
            if !entry.environments.is_empty() {
                all.push(listed(context, &project, &entry)?);
            }
        }
        if self.json {
            println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
            return Ok(());
        }
        if all.is_empty() {
            terminal::say(
                "No project has profiles yet. Add one with: keynook add NAME --profile dev",
            );
            return Ok(());
        }
        for (index, project) in all.iter().enumerate() {
            if index > 0 {
                println!();
            }
            println!(
                "{}  {}",
                terminal::out(&project.project, Style::Bold),
                terminal::out(&project.folder, Style::Dim)
            );
            print_profiles(&project.environments, "  ");
        }
        Ok(())
    }

    fn list(&self, context: &Context, project: &keynook_core::project::Project) -> Outcome {
        let entry = context.keynook.projects().load(project)?;
        let json = listed(context, project, &entry)?;
        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json).unwrap_or_default()
            );
            return Ok(());
        }
        if json.environments.is_empty() {
            terminal::say(&format!(
                "{} has no profiles; its keys are your own. Add one with: keynook add NAME --profile dev",
                project.name()
            ));
            return Ok(());
        }
        print_profiles(&json.environments, "");
        if json.current.is_none() {
            terminal::dim(
                "None is current, so commands use your own keys. Choose one with: keynook profile NAME",
            );
        }
        Ok(())
    }
}

/// A project's profiles and the names in each, never a value.
fn listed(
    context: &Context,
    project: &keynook_core::project::Project,
    entry: &keynook_core::project::ProjectEntry,
) -> Result<Listed, keynook_core::KeynookError> {
    let current = entry.current_environment();
    let mut environments = Vec::new();
    for environment in &entry.environments {
        environments.push(ListedEnvironment {
            name: environment.to_string(),
            current: current.as_ref() == Some(environment),
            protected: environment.is_protected(),
            keys: context
                .keynook
                .environment_keys(project, environment)?
                .iter()
                .map(ToString::to_string)
                .collect(),
        });
    }
    Ok(Listed {
        project: project.name(),
        folder: context.display(&project.root),
        current: current.map(|c| c.to_string()),
        environments,
    })
}

/// One line a profile: ● on the default one, how many keys, and whether it asks each time.
fn print_profiles(listed: &[ListedEnvironment], indent: &str) {
    let width = listed.iter().map(|e| e.name.len()).max().unwrap_or(0);
    for environment in listed {
        let mark = if environment.current {
            terminal::out("●", Style::Green)
        } else {
            "○".to_owned()
        };
        let mut detail = match environment.keys.len() {
            1 => "1 key".to_owned(),
            n => format!("{n} keys"),
        };
        if environment.current {
            detail.push_str(", default");
        }
        if environment.protected {
            detail.push_str(", asks every time");
        }
        println!(
            "{indent}{mark} {:<width$}  {}",
            environment.name,
            terminal::out(&detail, Style::Dim)
        );
    }
}
