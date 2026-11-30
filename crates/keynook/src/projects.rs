use keynook_core::KeynookError;
use keynook_core::project::{PROJECT_FILE_NAME, Profile, Project, ProjectFile, TrustStatus};

use crate::context::{Context, key_name};
use crate::profile::{current_directory, describe_project, require_project};
use crate::terminal::{self, Style, out};
use crate::{Failure, Outcome};

/// Show which key fills each name the project here reads.
///
/// A project lists the names its programs read in a .keynook file, which holds names only, so you
/// commit it. Once you allow it with keynook allow, every terminal in the folder gets those names,
/// and keynook run passes them too.
///
/// With a profile on, NAME_PROD fills NAME when you have one, else NAME does; a line like
/// DATABASE_URL = NEON_PROD_URL under [prod] fills it from any key. Store a profile's value with
/// keynook add NAME --profile prod, and switch with keynook profile prod.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct ProjectCommand {
    #[command(subcommand)]
    command: Option<ProjectSubcommand>,
    /// Show another profile instead.
    #[arg(long)]
    profile: Option<String>,
}

#[derive(clap::Subcommand, Debug)]
enum ProjectSubcommand {
    /// Show which key fills each name for the profile that's on.
    Show {
        /// Show another profile instead.
        #[arg(long)]
        profile: Option<String>,
    },
    /// Create a .keynook file in this folder, listing the names given, and allow it.
    Init(InitProject),
}

#[derive(clap::Args, Debug)]
pub struct InitProject {
    /// The names the project reads, like OPENAI_API_KEY.
    names: Vec<String>,
    /// Add a profile, like dev. Repeat it for more.
    #[arg(long = "profile")]
    profiles: Vec<String>,
    /// Replace a .keynook that's already here.
    #[arg(long)]
    force: bool,
}

impl ProjectCommand {
    /// Whether it changes what terminals load.
    pub fn changes_keys(&self) -> bool {
        matches!(self.command, Some(ProjectSubcommand::Init(_)))
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        match &self.command {
            None => show(&context, self.profile.as_deref()),
            Some(ProjectSubcommand::Show { profile }) => show(&context, profile.as_deref()),
            Some(ProjectSubcommand::Init(init)) => init.run(&context),
        }
    }
}

fn show(context: &Context, profile: Option<&str>) -> Outcome {
    require_project()?;
    describe_project(context, profile, None, true)?;
    Ok(())
}

impl InitProject {
    fn run(&self, context: &Context) -> Outcome {
        let names = self
            .names
            .iter()
            .map(|n| key_name(n))
            .collect::<Result<Vec<_>, _>>()?;
        let profiles = self
            .profiles
            .iter()
            .map(|p| Profile::new(p))
            .collect::<Result<Vec<_>, _>>()?;
        let file = current_directory().join(PROJECT_FILE_NAME);
        if file.exists() && !self.force {
            return Err(KeynookError::with_hint(
                format!("{} already exists.", context.display(&file)),
                "Edit it, or pass --force to start over.",
            )
            .into());
        }
        std::fs::write(&file, ProjectFile::starter(&names, &profiles))
            .map_err(|e| KeynookError::new(format!("Couldn't write {}: {e}", file.display())))?;
        // Profiles the file names are yours to fill, so make the ones you don't have yet.
        let book = context.vault.profile_book()?;
        for profile in profiles.iter().filter(|p| !book.has(p)) {
            context.vault.create_profile(profile)?;
            terminal::say(&format!("Made the profile {profile}."));
        }
        let Some(project) = Project::find(&current_directory()) else {
            return Ok(());
        };
        context.trust().allow(&project)?;
        terminal::say(&format!(
            "Created {} and allowed it. Commit it: it holds names only.",
            context.display(&project.file)
        ));
        describe_project(context, None, None, true)?;
        Ok(())
    }
}

/// Let the .keynook here give its names to terminals in this folder and keynook run.
///
/// Keynook loads a project only after you allow it, and again after its file changes, so a
/// repository you clone can't ask for your keys by itself. Read the file first.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Allow {}

impl Allow {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = require_project()?;
        project.parsed()?;
        context.trust().allow(&project)?;
        terminal::say(&format!(
            "Allowed {}. Terminals in this folder get its names from the next command.",
            context.display(&project.file)
        ));
        describe_project(&context, None, None, true)?;
        Ok(())
    }
}

/// Stop the .keynook here from giving its names to terminals and keynook run.
#[derive(clap::Args, Debug)]
pub struct Deny {}

impl Deny {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = require_project()?;
        context.trust().deny(&project)?;
        terminal::say(&format!(
            "{} won't load until you allow it again.",
            context.display(&project.file)
        ));
        Ok(())
    }
}

/// Show or switch the profile, like dev or prod, for the project here.
///
/// With prod on, the key you put in prod for NAME fills it when there is one, else NAME does.
/// Terminals in the folder switch at their next command. Make and rename profiles, and put keys
/// in them, with keynook profiles.
///
/// --here switches only the terminal you type it in, so two terminals in one project can run dev
/// and prod side by side; --here --reset hands it back to the folder's profile. For one command,
/// use keynook run --profile prod -- …
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct ProfileCommand {
    /// The profile to switch to. Leave it out to show the one that's on.
    name: Option<String>,
    /// Go back to the file's default profile, or with --here, to the folder's.
    #[arg(long)]
    reset: bool,
    /// Switch only this terminal, not every terminal in the folder.
    #[arg(long, conflicts_with = "global")]
    here: bool,
    /// Switch everywhere: every terminal, and the apps you open, unless a project or terminal chose its own.
    #[arg(long)]
    global: bool,
}

impl ProfileCommand {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if self.global {
            return self.switch_everywhere(&context);
        }
        let Some(project) = Project::find(&current_directory()) else {
            if self.name.is_none() && !self.reset && !self.here {
                return self.switch_everywhere(&context);
            }
            return Err(KeynookError::with_hint(
                format!("There's no {PROJECT_FILE_NAME} in this folder or any folder above it."),
                format!(
                    "Switch every terminal and app with: keynook profile {} --global, or start a project here: keynook project init NAME…",
                    self.name.as_deref().unwrap_or("prod")
                ),
            )
            .into());
        };
        if self.name.is_none() && !self.reset {
            describe_project(&context, None, None, true)?;
            return Ok(());
        }
        if self.here {
            return self.switch_this_terminal(&context, &project);
        }
        if !matches!(context.trust().status(&project), TrustStatus::Allowed(_)) {
            return Err(KeynookError::with_hint(
                format!("{} isn't allowed.", context.display(&project.file)),
                "Read it, then run: keynook allow",
            )
            .into());
        }
        let file = project.parsed()?;
        let profile = if self.reset {
            None
        } else {
            self.name.as_deref().map(Profile::new).transpose()?
        };
        if let Some(profile) = &profile
            && !file.profiles.is_empty()
            && !file.profiles.contains(profile)
        {
            let names: Vec<&str> = file.profiles.iter().map(Profile::name).collect();
            return Err(KeynookError::with_hint(
                format!(
                    "This project has no profile {profile}; it has {}.",
                    names.join(", ")
                ),
                format!(
                    "Add [{profile}] to {} first.",
                    context.display(&project.file)
                ),
            )
            .into());
        }
        context.trust().choose(profile.as_ref(), &project)?;
        let on = profile.clone().unwrap_or_else(|| file.default_profile());
        terminal::say(&format!(
            "Profile {on} is on here. Terminals in this folder switch at their next command."
        ));
        if let Ok(terminal_profile) = std::env::var("KEYNOOK_PROFILE")
            && !terminal_profile.is_empty()
        {
            terminal::dim(&format!(
                "This terminal stays on {terminal_profile}, set with --here. To follow the folder: keynook profile --here --reset"
            ));
        }
        describe_project(&context, None, None, true)?;
        Ok(())
    }

    /// Saves the profile for every terminal and app, gives apps its values now, and tells open
    /// terminals to load their keys again.
    fn switch_everywhere(&self, context: &Context) -> Outcome {
        let store = context.preferences();
        let mut preferences = store.load();
        if self.name.is_none() && !self.reset {
            match context.global_profile() {
                Some(profile) => {
                    println!("Profile {profile} is on everywhere.");
                    print_overrides(context, &profile);
                }
                None => println!("No profile is on everywhere: every key goes by its own name."),
            }
            return Ok(());
        }
        let profile = if self.reset {
            None
        } else {
            self.name.as_deref().map(Profile::new).transpose()?
        };
        if let Some(profile) = &profile
            && !context.vault.profile_book()?.has(profile)
        {
            return Err(KeynookError::with_hint(
                format!("There's no profile called {profile}."),
                format!("Make it with: keynook profiles new {profile}"),
            )
            .into());
        }
        preferences.profile = profile.as_ref().map(|p| p.name().to_owned());
        store.save(&preferences)?;
        let results = context.vault.publish_all()?;
        context.keys_changed();
        let apps = if context.vault.gives_apps_keys() {
            "; apps you open from now on get its values, so quit and reopen the ones that are open"
        } else {
            ""
        };
        match &profile {
            Some(profile) => {
                terminal::say(&format!(
                    "Profile {profile} is on everywhere. Terminals switch at their next command{apps}."
                ));
                if !print_overrides(context, profile) {
                    terminal::dim(&format!(
                        "No key is in {profile} yet. Add one with: keynook add NAME --profile {profile}"
                    ));
                }
            }
            None => terminal::say(&format!(
                "No profile is on everywhere now. Terminals switch at their next command{}.",
                if context.vault.gives_apps_keys() {
                    "; reopen apps to give them the plain keys"
                } else {
                    ""
                }
            )),
        }
        for result in results {
            if let keynook_core::vault::Outcome::Failed(error) = result.outcome {
                terminal::warn(&format!("{}: {}", result.name, error.message));
            }
        }
        if let Some(project) = Project::find(&current_directory())
            && let Some(saved) = context.trust().chosen(&project)
        {
            terminal::dim(&format!(
                "This folder keeps its own profile, {saved}. To follow the global one: keynook profile --reset"
            ));
        }
        Ok(())
    }

    /// Only the shell function can change the terminal's own environment: it sets
    /// KEYNOOK_PROFILE after this succeeds and loads the keys again. This checks the profile and
    /// shows what it fills.
    fn switch_this_terminal(&self, context: &Context, project: &Project) -> Outcome {
        if std::env::var_os("KEYNOOK_SHELL").is_none() {
            return Err(KeynookError::with_hint(
                "--here switches the terminal you type it in, which needs Keynook connected to it.",
                format!(
                    "Turn Terminals on in Settings, or set it yourself: export KEYNOOK_PROFILE={}",
                    self.name.as_deref().unwrap_or("prod")
                ),
            )
            .into());
        }
        if !matches!(context.trust().status(project), TrustStatus::Allowed(_)) {
            return Err(KeynookError::with_hint(
                format!("{} isn't allowed.", context.display(&project.file)),
                "Read it, then run: keynook allow",
            )
            .into());
        }
        if self.reset {
            terminal::say("This terminal follows the folder's profile again.");
            describe_project(context, None, None, false)?;
            return Ok(());
        }
        let file = project.parsed()?;
        let Some(profile) = self.name.as_deref().map(Profile::new).transpose()? else {
            return Ok(());
        };
        if !file.profiles.is_empty() && !file.profiles.contains(&profile) {
            let names: Vec<&str> = file.profiles.iter().map(Profile::name).collect();
            return Err(KeynookError::with_hint(
                format!(
                    "This project has no profile {profile}; it has {}.",
                    names.join(", ")
                ),
                format!(
                    "Add [{profile}] to {} first.",
                    context.display(&project.file)
                ),
            )
            .into());
        }
        terminal::say(&format!(
            "Profile {profile} is on in this terminal only. Other terminals in the folder keep theirs."
        ));
        describe_project(
            context,
            Some(profile.name()),
            Some("this terminal only, set with keynook profile --here"),
            true,
        )?;
        Ok(())
    }
}

/// Which names the global profile fills, from which key, and whether apps get them too.
/// Returns false when no key belongs to the profile.
fn print_overrides(context: &Context, profile: &Profile) -> bool {
    let entries = context.vault.entries().unwrap_or_default();
    let for_apps = context.vault.app_overrides(&entries);
    let book = context.vault.profile_book().unwrap_or_default();
    let mut filled: Vec<_> = book
        .members_of(profile)
        .filter(|m| entries.iter().any(|e| e.name == m.key))
        .map(|m| (m.fills.clone(), m.key.clone()))
        .collect();
    filled.sort();
    let width = filled
        .iter()
        .map(|(base, _)| base.as_str().len())
        .max()
        .unwrap_or(0);
    for (base, key) in &filled {
        let reach = if context.vault.gives_apps_keys() && !for_apps.contains_key(base) {
            out(
                &format!("  terminals only: {base} is kept out of apps"),
                Style::Dim,
            )
        } else {
            String::new()
        };
        println!(
            "  {}  ← {key}{reach}",
            out(&format!("{:width$}", base.as_str()), Style::Bold)
        );
    }
    !filled.is_empty()
}

#[allow(dead_code)]
fn usage(message: &str) -> Failure {
    Failure::usage(message)
}
