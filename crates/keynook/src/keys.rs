//! Keys: add, change, rename, remove, list, and the two ways a person reads one.

use keynook_core::KeynookError;
use serde::Serialize;

use crate::clipboard;
use crate::context::{Context, env_name, key_name};
use crate::input::ValueInput;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Store a new key and share it with every new terminal and app, as an environment variable.
///
/// Asks for the value with typing hidden, or reads it from a pipe or --paste. With no
/// terminal and no input, as when an agent runs it, a dialog asks you for it. With approval
/// on, sharing asks you first. --private keeps the key for keynook run only.
#[derive(clap::Args, Debug)]
pub struct Add {
    name: String,
    #[command(flatten)]
    input: ValueInput,
    /// Keep it out of terminals and apps: only keynook run hands it out.
    #[arg(long)]
    private: bool,
    /// New keys are shared already; kept so scripts written for 1.x still run.
    #[arg(long, hide = true, conflicts_with = "private")]
    share: bool,
    /// Store it in a profile of the project here (dev, qa, prod...), not as your own
    /// key. The profile is created with its first key.
    #[arg(long, alias = "env", value_name = "PROFILE", conflicts_with_all = ["private", "share"])]
    profile: Option<String>,
}

impl Add {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        if let Some(environment) = env_name(self.profile.as_ref())? {
            let project = context.project_here()?;
            if context
                .keynook
                .environment_value(&project, &environment, &name)?
                .is_some()
            {
                return Err(KeynookError::with_hint(
                    format!("{name} is already in {} {environment}.", project.name()),
                    format!("Replace its value with: keynook set {name} --profile {environment}"),
                )
                .into());
            }
            let value = self.input.read(&name)?;
            context
                .keynook
                .add_to_environment(&project, &environment, &name, &value, false)?;
            terminal::say(&format!(
                "Added {name} to {} {environment}. Commands there get it with that profile.",
                project.name()
            ));
            return Ok(());
        }
        if context.keynook.value(&name)?.is_some() {
            return Err(KeynookError::with_hint(
                format!("{name} is already in the {}.", context.keynook.store_name),
                format!("Replace its value with: keynook set {name}"),
            )
            .into());
        }
        let value = self.input.read(&name)?;
        context.keynook.add(&name, &value, false)?;
        if self.private {
            terminal::say(&format!("Added {name}. Only keynook run hands it out."));
            return Ok(());
        }
        share_new(&context, &name)
    }
}

/// Replace a key's value. A key that wasn't there yet is added and shared, as keynook add does.
#[derive(clap::Args, Debug)]
pub struct Set {
    name: String,
    #[command(flatten)]
    input: ValueInput,
    /// Change it in a profile of the project here (dev, qa, prod...).
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Set {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        if let Some(environment) = env_name(self.profile.as_ref())? {
            let project = context.project_here()?;
            let value = self.input.read(&name)?;
            context
                .keynook
                .add_to_environment(&project, &environment, &name, &value, true)?;
            terminal::say(&format!(
                "Saved {name} in {} {environment}.",
                project.name()
            ));
            return Ok(());
        }
        let value = self.input.read(&name)?;
        let new = context.keynook.value(&name)?.is_none();
        context.keynook.add(&name, &value, true)?;
        if new {
            return share_new(&context, &name);
        }
        terminal::say(&format!("Saved {name}."));
        if context.keynook.shared_keys().load().contains(&name) {
            // Terminals and apps opened from now on get the new value.
            return crate::share::report(&crate::share::sync(&context, &[]));
        }
        Ok(())
    }
}

/// Shares a key just added, as every new key is. When sharing fails (approval refused, say) the
/// key stays stored and private, and the person is told how to share it later.
fn share_new(context: &Context, name: &keynook_core::KeyName) -> Outcome {
    match crate::share::share(context, name) {
        Ok(applied) => {
            terminal::say(&format!(
                "Added {name}. New terminals and apps get it as ${name}; ones already open don't."
            ));
            crate::share::report(&applied)
        }
        Err(error) => {
            terminal::warn(&format!(
                "Added {name}, but kept it private: {}",
                error.message
            ));
            terminal::dim(&format!("Share it later with: keynook share {name}"));
            Err(Failure::Exit(1))
        }
    }
}

/// Give a key a new name, keeping its value. Projects that used it follow.
#[derive(clap::Args, Debug)]
pub struct Rename {
    old: String,
    new: String,
    /// Rename it in a profile of the project here instead.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Rename {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let (old, new) = (key_name(&self.old)?, key_name(&self.new)?);
        if let Some(environment) = env_name(self.profile.as_ref())? {
            let project = context.project_here()?;
            context
                .keynook
                .rename_in_environment(&project, &environment, &old, &new)?;
            terminal::say(&format!(
                "Renamed {old} to {new} in {} {environment}.",
                project.name()
            ));
            return Ok(());
        }
        let was_shared = context.keynook.shared_keys().load().contains(&old);
        context.keynook.rename(&old, &new)?;
        terminal::say(&format!("Renamed {old} to {new}."));
        if was_shared {
            crate::share::sync(&context, std::slice::from_ref(&old));
        }
        Ok(())
    }
}

/// Delete a key from the secret store.
#[derive(clap::Args, Debug)]
pub struct Remove {
    name: String,
    /// Don't ask first.
    #[arg(long, short)]
    yes: bool,
    /// Delete it from a profile of the project here, not your own key.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Remove {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        if !self.yes {
            if !terminal::stdin_is_terminal() {
                return Err(Failure::usage(format!(
                    "Add --yes to remove {name} without asking."
                )));
            }
            if !terminal::confirm(&format!("Delete {name}? Its value can't be recovered.")) {
                return Err(Failure::Exit(1));
            }
        }
        if let Some(environment) = env_name(self.profile.as_ref())? {
            let project = context.project_here()?;
            if context
                .keynook
                .remove_from_environment(&project, &environment, &name)?
            {
                terminal::say(&format!(
                    "Deleted {name} from {} {environment}.",
                    project.name()
                ));
                return Ok(());
            }
            return Err(KeynookError::new(format!(
                "There's no {name} in {} {environment}.",
                project.name()
            ))
            .into());
        }
        let was_shared = context.keynook.shared_keys().load().contains(&name);
        if context.keynook.remove(&name)? {
            terminal::say(&format!("Deleted {name}."));
            if was_shared {
                crate::share::sync(&context, std::slice::from_ref(&name));
            }
            Ok(())
        } else {
            Err(KeynookError::new(format!("There's no {name}.")).into())
        }
    }
}

/// Show your keys. Values stay hidden; a short hint helps you recognise each.
#[derive(clap::Args, Debug)]
pub struct List {
    /// Names only, as JSON, for scripts and agents.
    #[arg(long)]
    json: bool,
    /// The names in a profile of the project here instead.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

#[derive(Serialize)]
struct ListedKey {
    name: String,
}

impl List {
    pub fn is_json(&self) -> bool {
        self.json
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let keys = match env_name(self.profile.as_ref())? {
            Some(environment) => {
                let project = context.project_here()?;
                context.keynook.environment_keys(&project, &environment)?
            }
            None => context.keynook.keys()?,
        };
        if self.json {
            let listed: Vec<ListedKey> = keys
                .iter()
                .map(|k| ListedKey {
                    name: k.to_string(),
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&listed).unwrap_or_default()
            );
            return Ok(());
        }
        if keys.is_empty() {
            terminal::say("No keys yet. Add one: keynook add NAME");
            return Ok(());
        }
        let width = keys.iter().map(|k| k.as_str().len()).max().unwrap_or(0);
        let show_hints = self.profile.is_none() && terminal::is_terminal(terminal::Stream::Out);
        for key in &keys {
            if show_hints {
                let hint = match context.keynook.value(key) {
                    Ok(Some(value)) => value.hint(),
                    Ok(None) => "gone".into(),
                    Err(_) => "can't read".into(),
                };
                println!("{key:<width$}  {}", terminal::out(&hint, Style::Dim));
            } else {
                println!("{key}");
            }
        }
        Ok(())
    }
}

/// Names only, one per line.
pub fn list_names(context: &Context) -> Outcome {
    for key in context.keynook.keys()? {
        println!("{key}");
    }
    Ok(())
}

/// Print a key's value. Only for a person at a terminal; asks with Touch ID, Windows Hello
/// or the device password every time, even with approval off.
#[derive(clap::Args, Debug)]
pub struct Get {
    name: String,
    /// Print its value in a profile of the project here instead.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Get {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        require_person("print a value")?;
        let value = person_reads(&context, &name, self.profile.as_ref(), "show")?;
        println!("{}", value.exposed());
        Ok(())
    }
}

/// Copy a key's value to the clipboard; it clears again after a while. Asks with Touch ID,
/// Windows Hello or the device password every time, even with approval off.
#[derive(clap::Args, Debug)]
pub struct Copy {
    name: String,
    /// Seconds until the clipboard clears; 0 leaves it.
    #[arg(long)]
    clear_after: Option<u64>,
    /// Copy its value in a profile of the project here instead.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
}

impl Copy {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        require_person("copy a value")?;
        let value = person_reads(&context, &name, self.profile.as_ref(), "copy")?;
        let seconds = self
            .clear_after
            .unwrap_or_else(|| u64::from(context.keynook.settings().clipboard_seconds));
        clipboard::copy(&context.executable, &value, seconds)?;
        if seconds == 0 {
            terminal::say(&format!("Copied {name}."));
        } else {
            terminal::say(&format!(
                "Copied {name}; the clipboard clears in {seconds} seconds."
            ));
        }
        Ok(())
    }
}

/// A value for a person, after they agree, every time and whatever the approval setting:
/// a value on screen or in the clipboard is out of Keynook's hands, and a program can fake
/// a terminal. Your own key, or with `profile` its value in that profile of the project
/// here. `verb` says what happens to it: show or copy.
fn person_reads(
    context: &Context,
    name: &keynook_core::KeyName,
    profile: Option<&String>,
    verb: &str,
) -> Result<keynook_core::SecretValue, KeynookError> {
    let Some(environment) = env_name(profile)? else {
        // Ask only about a value that is there.
        let value = context
            .keynook
            .value(name)?
            .ok_or_else(|| KeynookError::new(format!("There's no {name}.")))?;
        context.confirm_always(&format!("{verb} the value of {name}"))?;
        return Ok(value);
    };
    let project = context.project_here()?;
    let missing = || {
        KeynookError::new(format!(
            "There's no {name} in {} {environment}.",
            project.name()
        ))
    };
    // Ask only about a value that is there.
    if context
        .keynook
        .environment_value(&project, &environment, name)?
        .is_none()
    {
        return Err(missing());
    }
    context.confirm_always(&format!(
        "{verb} the value of {name} in {} {environment}",
        project.name()
    ))?;
    context
        .keynook
        .environment_value(&project, &environment, name)?
        .ok_or_else(missing)
}

/// Values reach only a person: both ends must be a terminal, which a program running
/// commands through pipes doesn't have.
fn require_person(what: &str) -> Result<(), KeynookError> {
    if terminal::stdin_is_terminal() && terminal::is_terminal(terminal::Stream::Out) {
        return Ok(());
    }
    Err(KeynookError::with_hint(
        format!("Keynook will only {what} in a terminal."),
        "Programs get keys with: keynook run -- <command>",
    ))
}

#[derive(clap::Args, Debug)]
pub struct ClipboardHelper {
    #[arg(long)]
    after: u64,
}

impl ClipboardHelper {
    pub fn run(&self) -> Outcome {
        clipboard::hold(self.after).map_err(Failure::from)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use keynook_core::approval::{Approval, Approver, Request};
    use keynook_core::paths::KeynookEnvironment;
    use keynook_core::store::MemoryStore;
    use keynook_core::{KeyName, Keynook};

    use super::person_reads;
    use crate::context::Context;

    /// Says no, and counts how often it was asked.
    struct Counting(AtomicUsize);

    impl Approver for Counting {
        fn approve(&self, _: &Request) -> Approval {
            self.0.fetch_add(1, Ordering::SeqCst);
            Approval::Denied
        }
    }

    #[test]
    fn showing_or_copying_a_value_asks_even_with_approval_off() {
        let home = tempfile::tempdir().unwrap();
        let approver = Arc::new(Counting(AtomicUsize::new(0)));
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let context = Context {
            keynook: Keynook {
                environment: environment.clone(),
                store: Arc::new(MemoryStore::with(&[("API_KEY", "secret-value-1")])),
                approver: approver.clone(),
                store_name: "test store",
            },
            environment,
            executable: String::new(),
        };
        assert!(!context.keynook.settings().approval, "approval starts off");
        let name = KeyName::new("API_KEY").unwrap();
        for verb in ["show", "copy"] {
            assert!(
                person_reads(&context, &name, None, verb).is_err(),
                "a no stops it"
            );
        }
        assert_eq!(approver.0.load(Ordering::SeqCst), 2, "asked each time");
        let missing = KeyName::new("NOT_THERE").unwrap();
        assert!(person_reads(&context, &missing, None, "show").is_err());
        assert_eq!(approver.0.load(Ordering::SeqCst), 2, "nothing to ask about");
    }
}
