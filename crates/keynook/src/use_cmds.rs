use std::process::Command;

use keynook_core::env_format::EnvFormat;
use keynook_core::vault::LookupResult;
use keynook_core::{KeyName, KeynookError, SecretValue};

use crate::context::{Context, key_name};
use crate::profile::ActiveProfile;
use crate::terminal::{self, Stream};
use crate::{Failure, Outcome, clipboard, hardening};

/// Stops a value from reaching the terminal's scrollback unless the person asked for it.
fn require_safe_output(reveal: bool, example: &str) -> Result<(), KeynookError> {
    if reveal || !terminal::is_terminal(Stream::Out) {
        return Ok(());
    }
    Err(KeynookError::with_hint(
        "Keynook doesn't print secrets to the terminal unless you ask.",
        format!("Use it in a pipe or $({example}), or add --reveal to show it here."),
    ))
}

/// Print one key's value, for scripts: $(keynook get NAME).
#[derive(clap::Args, Debug)]
pub struct Get {
    /// The key to print.
    name: String,
    /// Print the value even when the output is the terminal.
    #[arg(long)]
    reveal: bool,
}

impl Get {
    pub fn run(&self) -> Outcome {
        let name = key_name(&self.name)?;
        require_safe_output(self.reveal, &format!("keynook get {name}"))?;
        let value = Context::current().vault.value(&name)?;
        println!("{}", value.exposed());
        Ok(())
    }
}

/// Copy a key's value to the clipboard, and clear it again after a while.
///
/// The copy is marked so clipboard managers that honour the marker don't keep it in their history.
#[derive(clap::Args, Debug)]
pub struct Copy {
    /// The key to copy.
    name: String,
    /// Seconds until the clipboard is cleared; 0 leaves it. Default: the Settings timer, 45 s unless changed.
    #[arg(long)]
    clear_after: Option<u64>,
}

impl Copy {
    pub fn run(&self) -> Outcome {
        let name = key_name(&self.name)?;
        let context = Context::current();
        let seconds = self
            .clear_after
            .unwrap_or(u64::from(context.preferences().load().clipboard_seconds));
        let value = context.vault.value(&name)?;
        clipboard::copy(&context.executable, &value, seconds)?;
        terminal::say(&if seconds == 0 {
            format!("Copied {name}.")
        } else {
            format!("Copied {name}. The clipboard clears in {seconds} seconds.")
        });
        Ok(())
    }
}

/// Puts a value from stdin on the clipboard and clears it later. Run by keynook itself.
#[derive(clap::Args, Debug)]
pub struct ClipboardHelper {
    #[arg(long)]
    after: u64,
}

impl ClipboardHelper {
    pub fn run(&self) -> Outcome {
        clipboard::hold(self.after)?;
        Ok(())
    }
}

/// The values for `names`, warning about the ones with no value.
fn read_values(
    context: &Context,
    names: &[KeyName],
    complete: &mut bool,
    what: &str,
) -> Result<Vec<(KeyName, SecretValue)>, KeynookError> {
    let mut entries = Vec::new();
    for lookup in context.vault.look_up(names) {
        match lookup.result {
            LookupResult::Found(value) => entries.push((lookup.name, value)),
            LookupResult::Missing => {
                *complete = false;
                terminal::warn(&format!(
                    "{} has no value in the {}; {what}.",
                    lookup.name, context.platform.store_name
                ));
            }
            LookupResult::Failed(error) => return Err(error),
        }
    }
    Ok(entries)
}

/// Run one command with your keys in its environment.
///
/// Keynook reads the keys from the secret store as the command starts, so it gets the current
/// values even where no shell loaded them, like cron jobs and editor tasks. Without --only it
/// passes the keys your shells get; an on-demand key goes only to a command that names it.
///
/// In a project you allowed, it also passes the names the project's .keynook lists, filled for the
/// profile that's on. --profile prod fills NAME from NAME_PROD for this command, in a project or not.
///
///   keynook run -- npm start
///   keynook run --only OPENAI_API_KEY -- python app.py
///   keynook run --profile prod -- npm run deploy
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Run {
    /// Pass only this key. Repeat it for more.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Fill each NAME from NAME_PROFILE, like prod. Overrides the project's profile.
    #[arg(long)]
    profile: Option<String>,
    /// Leave out the names the project here lists.
    #[arg(long)]
    no_project: bool,
    /// The command and its arguments, after --.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

impl Run {
    pub fn run(&self) -> Outcome {
        let arguments: &[String] = if self.command.first().is_some_and(|a| a == "--") {
            &self.command[1..]
        } else {
            &self.command
        };
        let Some(program) = arguments.first() else {
            return Err(Failure::usage(
                "Name a command to run, like: keynook run -- npm start",
            ));
        };
        let context = Context::current();
        let names: Vec<KeyName> = if self.only.is_empty() {
            context.vault.shell_names()?
        } else {
            self.only
                .iter()
                .map(|n| key_name(n))
                .collect::<Result<_, _>>()?
        };
        for name in &names {
            context.vault.require_registered(name)?;
        }
        let mut complete = true;
        let mut command = Command::new(program);
        command.args(&arguments[1..]);
        for (name, value) in read_values(&context, &names, &mut complete, "not passed")? {
            command.env(name.as_str(), value.exposed());
        }
        // The project's names and the profile's, filled after the rest so they win.
        let additions = ActiveProfile::current(
            &context,
            self.profile.as_deref(),
            !self.no_project,
            true,
            true,
        )?
        .additions(&context.vault, true)?;
        let keys: Vec<KeyName> = additions.iter().map(|(_, key)| key.clone()).collect();
        for ((variable, key), lookup) in additions.iter().zip(context.vault.look_up(&keys)) {
            match lookup.result {
                LookupResult::Found(value) => {
                    command.env(variable.as_str(), value.exposed());
                }
                LookupResult::Missing => terminal::warn(&format!(
                    "{key} has no value in the {}; {variable} not passed.",
                    context.platform.store_name
                )),
                LookupResult::Failed(error) => return Err(error.into()),
            }
        }
        hardening::restore();
        exec(command, program)
    }
}

/// Replaces this process with the command, so signals and the exit status are the command's own.
#[cfg(unix)]
fn exec(mut command: Command, program: &str) -> Outcome {
    use std::os::unix::process::CommandExt;
    let error = command.exec();
    terminal::say(&format!("keynook: couldn't run {program}: {error}"));
    Err(Failure::Exit(
        if error.kind() == std::io::ErrorKind::NotFound {
            127
        } else {
            126
        },
    ))
}

/// Windows has no exec: runs the command and exits with its status.
#[cfg(not(unix))]
fn exec(mut command: Command, program: &str) -> Outcome {
    match command.status() {
        Ok(status) => Err(Failure::Exit(status.code().unwrap_or(1))),
        Err(error) => {
            terminal::say(&format!("keynook: couldn't run {program}: {error}"));
            Err(Failure::Exit(
                if error.kind() == std::io::ErrorKind::NotFound {
                    127
                } else {
                    126
                },
            ))
        }
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy)]
pub enum Format {
    Sh,
    Powershell,
    Dotenv,
    Json,
}

/// Write your keys as shell exports, a .env file or JSON.
///
/// eval "$(keynook env)" loads them into the current shell; keynook env --format dotenv > .env
/// writes a file. Without --only it writes the keys your shells get. A key with no value is left
/// out with a warning, and the exit status is 1.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Env {
    /// sh, powershell, dotenv or json.
    #[arg(long, value_enum, default_value = "sh")]
    format: Format,
    /// Write only this key. Repeat it for more.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Write to the terminal too.
    #[arg(long)]
    reveal: bool,
    /// Also write each NAME filled from NAME_PROFILE, like prod.
    #[arg(long)]
    profile: Option<String>,
    /// Also write the names the allowed project here lists. Terminals load keys with this.
    #[arg(long)]
    project: bool,
}

impl Env {
    pub fn run(&self) -> Outcome {
        require_safe_output(self.reveal, "keynook env")?;
        let context = Context::current();
        let names: Vec<KeyName> = if self.only.is_empty() {
            context.vault.shell_names()?
        } else {
            self.only
                .iter()
                .map(|n| key_name(n))
                .collect::<Result<_, _>>()?
        };
        for name in &names {
            context.vault.require_registered(name)?;
        }
        let mut complete = true;
        let mut entries = read_values(&context, &names, &mut complete, "left out")?;
        if self.project || self.profile.is_some() {
            let additions = ActiveProfile::current(
                &context,
                self.profile.as_deref(),
                self.project,
                true,
                true,
            )?
            .additions(&context.vault, true)?;
            let keys: Vec<KeyName> = additions.iter().map(|(_, key)| key.clone()).collect();
            for ((variable, key), lookup) in additions.iter().zip(context.vault.look_up(&keys)) {
                match lookup.result {
                    LookupResult::Found(value) => {
                        entries.retain(|(name, _)| name != variable);
                        entries.push((variable.clone(), value));
                    }
                    LookupResult::Missing => {
                        complete = false;
                        terminal::warn(&format!(
                            "{key} has no value in the {}; {variable} left out.",
                            context.platform.store_name
                        ));
                    }
                    LookupResult::Failed(error) => {
                        complete = false;
                        terminal::warn(&error.message);
                    }
                }
            }
        }
        let format = match self.format {
            Format::Sh => EnvFormat::Sh,
            Format::Powershell => EnvFormat::PowerShell,
            Format::Dotenv => EnvFormat::Dotenv,
            Format::Json => EnvFormat::Json,
        };
        print!("{}", format.render(&entries));
        if !complete {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}
