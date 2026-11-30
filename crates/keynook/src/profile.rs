use std::path::PathBuf;

use keynook_core::project::{
    PROJECT_FILE_NAME, Profile, Project, ProjectFile, Resolution, ResolutionEntry, Source,
    TrustRecord, TrustStatus,
};
use keynook_core::{KeyName, KeynookError, Vault};

use crate::context::Context;
use crate::terminal::{self, Style, out};

/// Where the profile that's on was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    Chosen,
    Terminal,
    Folder,
    Everywhere,
    FileDefault,
}

/// The profile on in this folder, and the project file that applies here, if it's allowed.
pub struct ActiveProfile {
    pub project: Option<Project>,
    pub file: Option<ProjectFile>,
    pub status: Option<TrustStatus>,
    pub profile: Option<Profile>,
    /// Why this profile is on, in words.
    pub reason: String,
    pub source: Option<ProfileSource>,
}

pub fn current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl ActiveProfile {
    /// `chosen` is --profile. With `use_project`, the .keynook here counts once it's allowed;
    /// one that isn't is left out, with a warning when `warn` is set. `use_terminal` counts the
    /// profile `keynook profile --here` gave this terminal.
    pub fn current(
        context: &Context,
        chosen: Option<&str>,
        use_project: bool,
        warn: bool,
        use_terminal: bool,
    ) -> Result<Self, KeynookError> {
        let chosen = chosen.map(Profile::new).transpose()?;
        // A terminal's own profile, from keynook profile --here or KEYNOOK_PROFILE. It applies in
        // projects only; outside one, only --profile fills names from NAME_PROFILE.
        let mut from_terminal = None;
        if use_terminal
            && let Ok(raw) = std::env::var("KEYNOOK_PROFILE")
            && !raw.is_empty()
        {
            from_terminal = Profile::new(&raw).ok();
            if from_terminal.is_none() && warn {
                terminal::warn(&format!(
                    "KEYNOOK_PROFILE={raw} isn't a profile name; this terminal follows the folder's."
                ));
            }
        }
        let global = context.global_profile();
        let project = if use_project {
            Project::find(&current_directory())
        } else {
            None
        };
        let Some(project) = project else {
            let source = if chosen.is_some() {
                Some(ProfileSource::Chosen)
            } else {
                global.as_ref().map(|_| ProfileSource::Everywhere)
            };
            let reason = if chosen.is_some() {
                "chosen with --profile"
            } else {
                "on everywhere"
            };
            return Ok(Self {
                project: None,
                file: None,
                status: None,
                profile: chosen.or(global),
                reason: reason.into(),
                source,
            });
        };
        let shown = context.display(&project.file);
        let status = context.trust().status(&project);
        let mut file = None;
        let mut record: Option<TrustRecord> = None;
        match &status {
            TrustStatus::Allowed(allowed) => {
                record = Some(allowed.clone());
                match project.parsed() {
                    Ok(parsed) => file = Some(parsed),
                    Err(error) if warn => {
                        terminal::warn(&format!("{} Its keys didn't load.", error.message))
                    }
                    Err(_) => {}
                }
            }
            TrustStatus::Changed if warn => terminal::warn(&format!(
                "{shown} changed since you allowed it. Read it, then run: keynook allow"
            )),
            TrustStatus::NotAllowed if warn => terminal::warn(&format!(
                "{shown} isn't allowed yet. To load its keys, run: keynook allow"
            )),
            _ => {}
        }
        if let (Some(terminal_profile), Some(parsed)) = (&from_terminal, &file)
            && !parsed.profiles.is_empty()
            && !parsed.profiles.contains(terminal_profile)
        {
            if warn {
                terminal::warn(&format!(
                    "This terminal's profile {terminal_profile} isn't in {shown}; it follows the folder's. Run: keynook profile --here --reset"
                ));
            }
            from_terminal = None;
        }
        let saved = record
            .as_ref()
            .and_then(|r| r.profile.as_deref())
            .and_then(|p| Profile::new(p).ok());
        let (profile, reason, source) = if let Some(chosen) = chosen {
            (
                Some(chosen),
                "chosen with --profile",
                Some(ProfileSource::Chosen),
            )
        } else if let Some(here) = from_terminal {
            (
                Some(here),
                "this terminal only, set with keynook profile --here",
                Some(ProfileSource::Terminal),
            )
        } else if let Some(saved) = saved {
            (
                Some(saved),
                "this folder, set with keynook profile",
                Some(ProfileSource::Folder),
            )
        } else if let Some(global) = global.filter(|g| {
            file.as_ref()
                .is_none_or(|f| f.profiles.is_empty() || f.profiles.contains(g))
        }) {
            (
                Some(global),
                "on everywhere, set with keynook profile --global",
                Some(ProfileSource::Everywhere),
            )
        } else if let Some(parsed) = &file {
            (
                Some(parsed.default_profile()),
                "the default",
                Some(ProfileSource::FileDefault),
            )
        } else {
            (None, "", None)
        };
        if let (Some(parsed), Some(profile)) = (&file, &profile)
            && !parsed.profiles.is_empty()
            && !parsed.profiles.contains(profile)
        {
            let names: Vec<&str> = parsed.profiles.iter().map(Profile::name).collect();
            return Err(KeynookError::new(format!(
                "{shown} has no profile {profile}; it has {}.",
                names.join(", ")
            )));
        }
        Ok(Self {
            project: Some(project),
            file,
            status: Some(status),
            profile,
            reason: reason.into(),
            source,
        })
    }

    /// Which key fills each name, or none when no profile is on.
    pub fn resolution(&self, vault: &Vault) -> Result<Option<Resolution>, KeynookError> {
        let Some(profile) = &self.profile else {
            return Ok(None);
        };
        Ok(Some(Resolution::new(
            profile.clone(),
            self.file.as_ref(),
            &vault.names()?,
            &vault.profile_book()?,
        )))
    }

    /// The names to add to a command's environment, each with the key that fills it. Says which
    /// names have no key yet.
    pub fn additions(
        &self,
        vault: &Vault,
        warn: bool,
    ) -> Result<Vec<(KeyName, KeyName)>, KeynookError> {
        let Some(resolution) = self.resolution(vault)? else {
            return Ok(Vec::new());
        };
        let mut additions = Vec::new();
        for entry in &resolution.entries {
            match &entry.key {
                Some(key) => additions.push((entry.variable.clone(), key.clone())),
                None if warn => terminal::warn(&format!(
                    "{} has no key for {}. Add it with: {}",
                    entry.variable,
                    resolution.profile,
                    add_command(entry, &resolution.profile)
                )),
                None => {}
            }
        }
        Ok(additions)
    }
}

/// The command that adds the key an entry is missing.
pub fn add_command(entry: &ResolutionEntry, profile: &Profile) -> String {
    if entry.source == Source::Line {
        format!("keynook add {}", entry.wanted)
    } else {
        format!("keynook add {} --profile {profile}", entry.variable)
    }
}

/// The project here, or an error that says how to start one.
pub fn require_project() -> Result<Project, KeynookError> {
    Project::find(&current_directory()).ok_or_else(|| {
        KeynookError::with_hint(
            format!("There's no {PROJECT_FILE_NAME} in this folder or any folder above it."),
            "Start one here with: keynook project init NAME…",
        )
    })
}

/// The project here, whether it's allowed, the profile on and what fills each name. `reason`
/// replaces why the profile is on, for a profile not saved yet.
pub fn describe_project(
    context: &Context,
    chosen: Option<&str>,
    reason: Option<&str>,
    use_terminal: bool,
) -> Result<(), KeynookError> {
    let mut active = ActiveProfile::current(context, chosen, true, false, use_terminal)?;
    if let Some(reason) = reason {
        active.reason = reason.into();
    }
    let Some(project) = &active.project else {
        return Ok(());
    };
    let shown = context.display(&project.file);
    let state = match &active.status {
        Some(TrustStatus::Allowed(_)) => out("allowed", Style::Green),
        Some(TrustStatus::Changed) => out("changed since you allowed it", Style::Yellow),
        _ => out("not allowed", Style::Yellow),
    };
    println!("{}  {state}", out(&shown, Style::Bold));
    let file = match &active.file {
        Some(file) => file.clone(),
        None => project.parsed()?,
    };
    let profile = active
        .profile
        .clone()
        .unwrap_or_else(|| file.default_profile());
    let others = if file.profiles.is_empty() {
        String::new()
    } else {
        let names: Vec<&str> = file.profiles.iter().map(Profile::name).collect();
        format!("; this file has {}", names.join(", "))
    };
    let reason = if active.reason.is_empty() {
        "the default"
    } else {
        &active.reason
    };
    println!(
        "Profile {} ({reason}{others})",
        out(profile.name(), Style::Bold)
    );
    let resolution = Resolution::new(
        profile.clone(),
        Some(&file),
        &context.vault.names()?,
        &context.vault.profile_book()?,
    );
    if resolution.entries.is_empty() {
        println!(
            "{}",
            out(
                "No names yet. List the names the project reads in the file, one per line.",
                Style::Dim
            )
        );
    } else {
        println!();
        let width = resolution
            .entries
            .iter()
            .map(|e| e.variable.as_str().len())
            .max()
            .unwrap_or(0);
        for entry in &resolution.entries {
            let name = out(&format!("{:width$}", entry.variable.as_str()), Style::Bold);
            match &entry.key {
                Some(key) => {
                    let note = if entry.source == Source::Line {
                        out(&format!("  [{profile}]"), Style::Dim)
                    } else {
                        String::new()
                    };
                    println!("  {name}  ← {key}{note}");
                }
                None => println!(
                    "  {name}  {}{}",
                    out("× no key yet: ", Style::Red),
                    add_command(entry, &profile)
                ),
            }
        }
    }
    match &active.status {
        Some(TrustStatus::Allowed(_)) => {}
        Some(TrustStatus::Changed) => {
            terminal::dim("Read the file, then run keynook allow to load it again.")
        }
        _ => terminal::dim("Run keynook allow to load these keys in this folder."),
    }
    Ok(())
}
