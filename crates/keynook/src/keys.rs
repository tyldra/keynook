//! Keys: add, change, rename, remove, list, and the two ways a person reads one.

use keynook_core::KeynookError;
use serde::Serialize;

use crate::clipboard;
use crate::context::{Context, key_name};
use crate::input::ValueInput;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Store a new key.
///
/// Asks for the value with typing hidden, or reads it from a pipe or --paste. With no
/// terminal and no input, as when an agent runs it, a dialog asks you for it.
#[derive(clap::Args, Debug)]
pub struct Add {
    name: String,
    #[command(flatten)]
    input: ValueInput,
    /// Also share it with every new terminal and app (asks you first), as keynook share does.
    #[arg(long)]
    share: bool,
}

impl Add {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        if context.keynook.value(&name)?.is_some() {
            return Err(KeynookError::with_hint(
                format!("{name} is already in the {}.", context.keynook.store_name),
                format!("Replace its value with: keynook set {name}"),
            )
            .into());
        }
        let value = self.input.read(&name)?;
        context.keynook.add(&name, &value, false)?;
        terminal::say(&format!("Added {name}."));
        if self.share {
            let applied = crate::share::share(&context, &name)?;
            terminal::say(&format!(
                "Shared {name}. New terminals and apps you open get it; ones already open don't."
            ));
            return crate::share::report(&applied);
        }
        Ok(())
    }
}

/// Replace a key's value.
#[derive(clap::Args, Debug)]
pub struct Set {
    name: String,
    #[command(flatten)]
    input: ValueInput,
}

impl Set {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        let value = self.input.read(&name)?;
        context.keynook.add(&name, &value, true)?;
        terminal::say(&format!("Saved {name}."));
        if context.keynook.shared_keys().load().contains(&name) {
            // Terminals and apps opened from now on get the new value.
            return crate::share::report(&crate::share::sync(&context, &[]));
        }
        Ok(())
    }
}

/// Give a key a new name, keeping its value. Projects that used it follow.
#[derive(clap::Args, Debug)]
pub struct Rename {
    old: String,
    new: String,
}

impl Rename {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let (old, new) = (key_name(&self.old)?, key_name(&self.new)?);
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
        let keys = context.keynook.keys()?;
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
        let show_hints = terminal::is_terminal(terminal::Stream::Out);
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

/// Print a key's value. Only for a person at a terminal, after approval.
#[derive(clap::Args, Debug)]
pub struct Get {
    name: String,
}

impl Get {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        require_person("print a value")?;
        context.confirm_person(&format!("show the value of {name}"))?;
        let value = context
            .keynook
            .value(&name)?
            .ok_or_else(|| KeynookError::new(format!("There's no {name}.")))?;
        println!("{}", value.exposed());
        Ok(())
    }
}

/// Copy a key's value to the clipboard; it clears again after a while.
#[derive(clap::Args, Debug)]
pub struct Copy {
    name: String,
    /// Seconds until the clipboard clears; 0 leaves it.
    #[arg(long)]
    clear_after: Option<u64>,
}

impl Copy {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = key_name(&self.name)?;
        require_person("copy a value")?;
        context.confirm_person(&format!("copy the value of {name}"))?;
        let value = context
            .keynook
            .value(&name)?
            .ok_or_else(|| KeynookError::new(format!("There's no {name}.")))?;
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
