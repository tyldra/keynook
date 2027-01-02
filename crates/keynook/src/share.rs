//! Sharing a key with every program: each new terminal, and apps you open.

use keynook_core::platform::command::SystemCommandRunner;
use keynook_core::project::Project;
use keynook_core::shared::{self, Applied, Place, Shell};
use keynook_core::shells;
use keynook_core::store::read_all;
use keynook_core::{KeyName, KeynookError};
use serde::Serialize;

use crate::context::{Context, key_name};
use crate::{Failure, Outcome, terminal};

/// Makes the startup files, the login item and the login session match the shared keys, and
/// takes `unshared` back out of the login session.
pub fn sync(context: &Context, unshared: &[KeyName]) -> Applied {
    let zdotdir = std::env::var("ZDOTDIR").ok();
    let login_shell = std::env::var("SHELL").ok();
    let place = Place {
        environment: &context.environment,
        executable: &context.executable,
        zdotdir: zdotdir.as_deref(),
        login_shell: login_shell.as_deref(),
    };
    shared::sync(&context.keynook, &place, unshared, &SystemCommandRunner)
}

/// Puts the shell block in or takes it out after a project starts or stops loading its
/// keys in shells.
pub fn sync_blocks(context: &Context) -> Applied {
    let zdotdir = std::env::var("ZDOTDIR").ok();
    let login_shell = std::env::var("SHELL").ok();
    let place = Place {
        environment: &context.environment,
        executable: &context.executable,
        zdotdir: zdotdir.as_deref(),
        login_shell: login_shell.as_deref(),
    };
    let shared = !context.keynook.shared_keys().load().is_empty();
    shared::sync_blocks(&place, shared)
}

/// Shares `name`.
pub fn share(context: &Context, name: &KeyName) -> Result<Applied, KeynookError> {
    share_all(context, std::slice::from_ref(name))
}

/// Shares every key in `names`, all or none: a name with no key stops it.
pub fn share_all(context: &Context, names: &[KeyName]) -> Result<Applied, KeynookError> {
    let stored = context.keynook.keys()?;
    if let Some(name) = names.iter().find(|name| !stored.contains(name)) {
        return Err(KeynookError::new(format!(
            "There's no {name} to share. Add it with: keynook add {name}"
        )));
    }
    let file = context.keynook.shared_keys();
    let mut keys = file.load();
    let before = keys.len();
    keys.extend(names.iter().cloned());
    if keys.len() != before {
        file.save(&keys)?;
    }
    Ok(sync(context, &[]))
}

/// Stops sharing every key in `names`, all or none: a name that isn't shared stops it.
pub fn unshare(context: &Context, names: &[KeyName]) -> Result<Applied, KeynookError> {
    let file = context.keynook.shared_keys();
    let mut keys = file.load();
    if let Some(name) = names.iter().find(|name| !keys.contains(*name)) {
        return Err(KeynookError::new(format!("{name} isn't shared.")));
    }
    for name in names {
        keys.remove(name);
    }
    file.save(&keys)?;
    Ok(sync(context, names))
}

pub fn report(applied: &Applied) -> Outcome {
    for line in &applied.done {
        terminal::say(line);
    }
    for problem in &applied.problems {
        terminal::warn(problem);
    }
    if applied.problems.is_empty() {
        Ok(())
    } else {
        Err(Failure::Exit(1))
    }
}

/// Give keys to every program: each new terminal, and apps you open from now on. Any
/// program, coding agents included, can then read them.
///
///   keynook share                 list the shared keys
///   keynook share NAME [NAME...]  share these
///   keynook share --all           share every key
///
/// The first shared key adds a marked block to your shell's startup file and a login item;
/// unsharing the last removes both.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Share {
    names: Vec<String>,
    /// Every key you have.
    #[arg(long, conflicts_with = "names")]
    all: bool,
    /// The shared keys as JSON, for scripts and agents.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Listed {
    shared: Vec<String>,
}

impl Share {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let names: Vec<KeyName> = if self.all {
            context.keynook.keys()?
        } else {
            self.names
                .iter()
                .map(|raw| key_name(raw))
                .collect::<Result<_, _>>()?
        };
        if names.is_empty() && !self.all {
            let shared: Vec<String> = context
                .keynook
                .shared_keys()
                .load()
                .iter()
                .map(ToString::to_string)
                .collect();
            if self.json {
                outln!(
                    "{}",
                    serde_json::to_string_pretty(&Listed { shared }).unwrap_or_default()
                );
            } else if shared.is_empty() {
                terminal::say("No keys are shared. Share one with: keynook share NAME");
            } else {
                for name in shared {
                    outln!("{name}");
                }
            }
            return Ok(());
        }
        let applied = share_all(&context, &names)?;
        terminal::say(&format!(
            "Shared {}. New terminals and apps you open get {}; ones already open don't.",
            listed(&names),
            if names.len() == 1 { "it" } else { "them" }
        ));
        report(&applied)
    }
}

/// Stop giving keys to every program. New terminals and apps won't get them.
///
///   keynook unshare NAME [NAME...]  stop sharing these
///   keynook unshare --all           stop sharing every key
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Unshare {
    #[arg(required_unless_present = "all")]
    names: Vec<String>,
    /// Every shared key.
    #[arg(long, conflicts_with = "names")]
    all: bool,
}

impl Unshare {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let names: Vec<KeyName> = if self.all {
            context.keynook.shared_keys().load().into_iter().collect()
        } else {
            self.names
                .iter()
                .map(|raw| key_name(raw))
                .collect::<Result<_, _>>()?
        };
        if names.is_empty() {
            terminal::say("No keys are shared.");
            return Ok(());
        }
        let applied = unshare(&context, &names)?;
        terminal::say(&format!(
            "{} {} no longer shared. New terminals and apps won't get {}; ones already open keep {} until they close.",
            listed(&names),
            if names.len() == 1 { "is" } else { "are" },
            if names.len() == 1 { "it" } else { "them" },
            if names.len() == 1 { "it" } else { "them" },
        ));
        report(&applied)
    }
}

/// "A", "A and B", "3 keys".
fn listed(names: &[KeyName]) -> String {
    match names {
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        many => format!("{} keys", many.len()),
    }
}

/// What the shell block and the login item run: prints the shared keys for a shell, or gives
/// them to the login session.
#[derive(clap::Args, Debug)]
pub struct SharedHelper {
    /// zsh, bash, fish, powershell, session, or here.
    target: String,
    /// For here: the shell.
    shell: Option<String>,
}

impl SharedHelper {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if self.target == "here" {
            let Some(shell) = self.shell.as_deref().and_then(Shell::parse) else {
                return Err(Failure::usage("Name the shell: keynook __shared here zsh"));
            };
            terminal::print(&here(&context, shell));
            return Ok(());
        }
        if self.target == "session" {
            let values = context.keynook.shared_values()?;
            if !context.environment.is_preview() {
                shared::publish(&context.environment, &values, &[], &SystemCommandRunner);
            }
            return Ok(());
        }
        let Some(shell) = Shell::parse(&self.target) else {
            return Err(Failure::usage(format!("Unknown shell: {}", self.target)));
        };
        shared::refresh_login_item(&context.environment, &context.executable);
        // Without them the shell gets no session token either, so the next one asks again.
        let values = match context.keynook.shared_values() {
            Ok(values) => values,
            Err(error) => {
                terminal::warn(&format!("keynook: {}", error.message));
                return Ok(());
            }
        };
        let token = shared::session_token(&context.environment);
        terminal::print(&shared::exports(shell, &values, token.as_deref()));
        Ok(())
    }
}

/// What the shell hook evaluates: the keys of the project the shell is now inside, after
/// taking out those it loaded before. Never fails: a problem loads nothing and says why.
fn here(context: &Context, shell: Shell) -> String {
    // The shell's own idea of the folder, as the hook matched it, symbolic links and all.
    let folder = std::env::var_os("PWD")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let previous: Vec<KeyName> = std::env::var(shells::NAMES)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|name| KeyName::new(name).ok())
        .collect();
    let previous_root = std::env::var(shells::FROM)
        .ok()
        .and_then(|state| state.rsplit_once(':').map(|(root, _)| root.to_owned()));
    let (state, values) = match shells::find(&context.environment, &folder) {
        None => (String::new(), Vec::new()),
        Some((state, root)) => {
            let entering = previous_root.as_deref() != Some(&*root.to_string_lossy());
            (state, project_values(context, &root, entering))
        }
    };
    let shared = context.keynook.shared_keys().load();
    let returning: Vec<KeyName> = previous
        .iter()
        .filter(|name| shared.contains(*name) && !values.iter().any(|(n, _)| n == *name))
        .cloned()
        .collect();
    let restore: Vec<_> = read_all(context.keynook.store.as_ref(), &returning)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    shells::script(shell, &previous, &restore, &values, &state)
}

/// The keys of the project at `root`. Says so on entering.
fn project_values(
    context: &Context,
    root: &std::path::Path,
    entering: bool,
) -> Vec<(KeyName, keynook_core::SecretValue)> {
    let project = Project::find(root);
    let plan = match context.keynook.plan(&project) {
        Ok(plan) => plan,
        Err(error) => {
            terminal::warn(&format!("keynook: {}", error.message));
            return Vec::new();
        }
    };
    let label = match &plan.environment {
        Some(environment) => format!("{} ({environment})", project.name()),
        None => project.name(),
    };
    match context.keynook.values(&plan) {
        Ok(values) => {
            if entering && !values.is_empty() {
                let names: Vec<&str> = values.iter().map(|(n, _)| n.as_str()).collect();
                terminal::dim(&format!("keynook: {label} · {}", names.join(" ")));
            }
            values
        }
        Err(error) => {
            terminal::warn(&format!("keynook: {}", error.message));
            Vec::new()
        }
    }
}
