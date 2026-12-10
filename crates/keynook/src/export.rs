//! `keynook export`: keys written out as .env files, never printed.

use std::path::{Path, PathBuf};

use keynook_core::KeynookError;
use keynook_core::export::{self, Keys, Selection};
use keynook_core::project::{EnvName, Project};
use serde::Serialize;

use crate::context::{Context, env_name, key_name};
use crate::terminal;
use crate::{Failure, Outcome};

/// Write keys out as .env files, for a server, a teammate or a tool that needs a real file.
///
///   keynook export OPENAI_API_KEY GH_TOKEN      some of your keys, in keys.env
///   keynook export --all                        every key of yours
///   keynook export --profile dev                the project here's dev profile, as .env.dev
///   keynook export --profile dev --profile qa   two profiles
///   keynook export --all-profiles               every profile of the project here
///   keynook export --profile dev --project shop --project api
///                                               dev of two projects, a folder each
///
/// The files go to a new folder in Downloads unless --to names a folder, or, for one file,
/// the file itself: a name with a dot, such as --to .env.dev. Each is readable only by you, never replaces a file
/// Keynook serves or one already there (unless --force), and is kept out of git. Values
/// are never printed.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Export {
    /// Your own keys to export, by name.
    names: Vec<String>,
    /// Every key of your own.
    #[arg(long)]
    all: bool,
    /// A profile to export. Repeat for more.
    #[arg(long = "profile", alias = "env", value_name = "PROFILE")]
    profiles: Vec<String>,
    /// Every profile of the projects.
    #[arg(long, conflicts_with = "profiles")]
    all_profiles: bool,
    /// The project whose profiles to export, by name or folder, instead of the one here.
    /// Repeat for more.
    #[arg(long = "project", value_name = "PROJECT")]
    projects: Vec<String>,
    /// Where: a folder, or for one file the file itself.
    #[arg(long, value_name = "PATH")]
    to: Option<PathBuf>,
    /// Replace files that are already there.
    #[arg(long)]
    force: bool,
    /// What was written as JSON, for scripts and agents: files and names, never values.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Written {
    file: String,
    names: Vec<String>,
}

impl Export {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let selection = self.selection(&context)?;
        if selection.keys.is_none() && selection.profiles.is_empty() {
            return Err(Failure::usage(
                "Say what to export: key names, --all, --profile NAME or --all-profiles.",
            ));
        }
        let (folder, single_file) = match &self.to {
            Some(path) if path.is_dir() || !looks_like_file(path) => (path.clone(), None),
            Some(path) => (
                path.parent().map(Path::to_owned).unwrap_or_default(),
                Some(path.clone()),
            ),
            None => (default_folder(&context), None),
        };
        let mut exports = context.keynook.exports(&selection, &folder)?;
        if let Some(file) = single_file {
            match exports.as_mut_slice() {
                [only] => only.file = file,
                // Several files need a folder: the path names one.
                _ => {
                    let folder = file;
                    exports = context.keynook.exports(&selection, &folder)?;
                }
            }
        }
        // Check every file first, so a clash leaves nothing half written.
        for export in &exports {
            if !self.force && std::fs::symlink_metadata(&export.file).is_ok() {
                return Err(KeynookError::with_hint(
                    format!("{} is already there.", context.display(&export.file)),
                    "Replace it with --force, or export somewhere else with --to.",
                )
                .into());
            }
        }
        let mut written = Vec::new();
        for export in &exports {
            export::write(export, self.force)?;
            written.push(Written {
                file: context.display(&export.file),
                names: export.names().iter().map(ToString::to_string).collect(),
            });
        }
        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&written).unwrap_or_default()
            );
            return Ok(());
        }
        for file in &written {
            let count = match file.names.len() {
                1 => "1 key".to_owned(),
                n => format!("{n} keys"),
            };
            terminal::say(&format!("Wrote {count} to {}", file.file));
            if !file.names.is_empty() {
                terminal::dim(&format!("  {}", file.names.join(" ")));
            }
        }
        terminal::dim("The files hold the values in plain text. Delete them when you're done.");
        Ok(())
    }

    fn selection(&self, context: &Context) -> Result<Selection, Failure> {
        let keys = if self.all {
            Some(Keys::All)
        } else if self.names.is_empty() {
            None
        } else {
            Some(Keys::Named(
                self.names
                    .iter()
                    .map(|raw| key_name(raw))
                    .collect::<Result<_, _>>()?,
            ))
        };
        let mut profiles = Vec::new();
        if !self.profiles.is_empty() || self.all_profiles {
            let projects = if self.projects.is_empty() {
                vec![context.project_here()?]
            } else {
                self.projects
                    .iter()
                    .map(|raw| find_project(context, raw))
                    .collect::<Result<_, _>>()?
            };
            let mut seen = Vec::new();
            for project in projects {
                // The same project named twice, by name and by folder, exports once.
                if seen.contains(&project.id) {
                    continue;
                }
                seen.push(project.id.clone());
                let entry = context.keynook.projects().load(&project)?;
                if self.all_profiles {
                    if entry.environments.is_empty() {
                        return Err(KeynookError::with_hint(
                            format!("{} has no profiles.", project.name()),
                            "Start one with: keynook profile dev --new",
                        )
                        .into());
                    }
                    for profile in &entry.environments {
                        profiles.push((project.clone(), profile.clone()));
                    }
                    continue;
                }
                for raw in &self.profiles {
                    let profile = env_name(Some(raw))?.expect("a name was given");
                    if !entry.environments.contains(&profile) {
                        return Err(no_profile(&project, &profile).into());
                    }
                    profiles.push((project.clone(), profile));
                }
            }
        } else if !self.projects.is_empty() {
            return Err(Failure::usage(
                "Say which profiles: --profile NAME or --all-profiles.",
            ));
        }
        Ok(Selection { keys, profiles })
    }
}

fn no_profile(project: &Project, profile: &EnvName) -> KeynookError {
    KeynookError::with_hint(
        format!("{} has no {profile} profile.", project.name()),
        "See its profiles with: keynook profile",
    )
}

/// Whether `--to` names a file rather than a folder: .env, .env.dev, keys.env and the like
/// have a dot; a new folder doesn't.
fn looks_like_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().contains('.'))
}

/// A project by folder, or by the name of one Keynook knows.
fn find_project(context: &Context, raw: &str) -> Result<Project, KeynookError> {
    let path = Path::new(raw);
    if path.is_dir() {
        let folder = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        return Ok(Project::find(&folder));
    }
    let known = context.keynook.profile_projects(None)?;
    let matches: Vec<Project> = known
        .into_iter()
        .map(|(project, _)| project)
        .filter(|project| project.name().eq_ignore_ascii_case(raw))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(KeynookError::with_hint(
            format!("There's no project called {raw} with profiles."),
            "See every project's profiles with: keynook profile --all",
        )),
        several => Err(KeynookError::with_hint(
            format!("Several projects are called {raw}."),
            format!(
                "Name its folder instead: {}",
                several
                    .iter()
                    .map(|p| context.display(&p.root))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

/// A new folder in Downloads (or the home folder), named for today.
fn default_folder(context: &Context) -> PathBuf {
    let home = &context.environment.home;
    let downloads = home.join("Downloads");
    let parent = if downloads.is_dir() {
        downloads
    } else {
        home.clone()
    };
    let date = time::OffsetDateTime::now_utc().date();
    let base = format!("Keynook export {date}");
    let mut folder = parent.join(&base);
    let mut number = 2;
    while folder.exists() {
        folder = parent.join(format!("{base} {number}"));
        number += 1;
    }
    folder
}
