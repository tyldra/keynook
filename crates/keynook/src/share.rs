//! Sharing a key with every program: each new terminal, and apps you open.

use keynook_core::platform::command::SystemCommandRunner;
use keynook_core::project::Project;
use keynook_core::shared::{self, Applied, Place, Shell};
use keynook_core::shells;
use keynook_core::store::read_all;
use keynook_core::{Access, KeyName, KeynookError};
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
    let values = context.keynook.shared_values().unwrap_or_default();
    shared::apply(&place, &values, unshared, &SystemCommandRunner)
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

/// Shares `name`, after the person agrees.
pub fn share(context: &Context, name: &KeyName) -> Result<Applied, KeynookError> {
    if context.keynook.value(name)?.is_none() {
        return Err(KeynookError::new(format!(
            "There's no {name} to share. Add it with: keynook add {name}"
        )));
    }
    let file = context.keynook.shared_keys();
    let mut keys = file.load();
    if !keys.contains(name) {
        context.confirm_person(&format!("share {name} with every program"))?;
        keys.insert(name.clone());
        file.save(&keys)?;
    }
    Ok(sync(context, &[]))
}

/// Stops sharing `name`.
pub fn unshare(context: &Context, name: &KeyName) -> Result<Applied, KeynookError> {
    let file = context.keynook.shared_keys();
    let mut keys = file.load();
    if !keys.remove(name) {
        return Err(KeynookError::new(format!("{name} isn't shared.")));
    }
    file.save(&keys)?;
    Ok(sync(context, std::slice::from_ref(name)))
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

/// Give a key to every program: each new terminal, and apps you open from now on. Asks you
/// first, since any program, coding agents included, can then read it.
///
/// Without a name, lists the shared keys. The first shared key adds a marked block to your
/// shell's startup file and a login item; unsharing the last removes both.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Share {
    name: Option<String>,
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
        let Some(name) = &self.name else {
            let shared: Vec<String> = context
                .keynook
                .shared_keys()
                .load()
                .iter()
                .map(ToString::to_string)
                .collect();
            if self.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&Listed { shared }).unwrap_or_default()
                );
            } else if shared.is_empty() {
                terminal::say("No keys are shared. Share one with: keynook share NAME");
            } else {
                for name in shared {
                    println!("{name}");
                }
            }
            return Ok(());
        };
        let name = key_name(name)?;
        let applied = share(&context, &name)?;
        terminal::say(&format!(
            "Shared {name}. New terminals and apps you open get it; ones already open don't."
        ));
        report(&applied)
    }
}

/// Stop giving a key to every program. New terminals and apps won't get it.
#[derive(clap::Args, Debug)]
pub struct Unshare {
    name: String,
}

impl Unshare {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        let applied = unshare(&context, &name)?;
        terminal::say(&format!(
            "{name} is no longer shared. New terminals and apps won't get it; ones already open keep it until they close."
        ));
        report(&applied)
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
            print!("{}", here(&context, shell));
            return Ok(());
        }
        let values = context.keynook.shared_values().unwrap_or_default();
        if self.target == "session" {
            if !context.environment.is_preview() {
                shared::publish(&context.environment, &values, &[], &SystemCommandRunner);
            }
            return Ok(());
        }
        let Some(shell) = Shell::parse(&self.target) else {
            return Err(Failure::usage(format!("Unknown shell: {}", self.target)));
        };
        shared::refresh_login_item(&context.environment, &context.executable);
        let token = shared::session_token(&context.environment);
        print!("{}", shared::exports(shell, &values, token.as_deref()));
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
    let previous_root = std::env::var(shells::STATE)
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

/// The keys of the project at `root`, after approval when it's on. Says so on entering.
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
    match context
        .keynook
        .access(&plan, Some("this shell"), time::OffsetDateTime::now_utc())
    {
        Access::Granted(_) => {}
        Access::Denied | Access::Unavailable(_) => {
            terminal::dim(&format!(
                "keynook: {label}'s keys didn't load (not approved). Leave and come back to ask again."
            ));
            return Vec::new();
        }
    }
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
