use std::io::Read;

use keynook_core::key_file::KeyFileFormat;
use keynook_core::project::Profile;
use keynook_core::vault::{KeyStatus, SessionState, Stored};
use keynook_core::{KeyName, KeyScope, KeynookError, Publication};
use serde::Serialize;

use crate::context::{Context, key_name};
use crate::input::{ValueInput, report_publication};
use crate::terminal::{self, Style, out};
use crate::{Failure, Outcome};

/// Show each key, a hint to recognise its value, and where it goes.
#[derive(clap::Args, Debug, Default)]
pub struct List {
    /// Print JSON. It never includes values.
    #[arg(long, conflicts_with = "show")]
    json: bool,
    /// Show each full value instead of a hint. The values stay in the terminal's scrollback.
    #[arg(long)]
    show: bool,
}

#[derive(Serialize)]
struct ListEntry {
    apps: &'static str,
    length: Option<usize>,
    name: String,
    scope: &'static str,
    stored: &'static str,
}

impl List {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let statuses = context.vault.status()?;
        if self.json {
            let entries: Vec<ListEntry> = statuses
                .iter()
                .map(|status| {
                    let (stored, length) = match &status.stored {
                        Stored::Found(hint) => ("present", Some(hint.length)),
                        Stored::Missing => ("missing", None),
                        Stored::Failed(_) => ("unreadable", None),
                    };
                    let apps = match status.session {
                        SessionState::Current => "current",
                        SessionState::Stale => "stale",
                        SessionState::Absent => "absent",
                        SessionState::Unavailable => "unavailable",
                        SessionState::Unknown(_) => "unknown",
                    };
                    ListEntry {
                        apps,
                        length,
                        name: status.name.to_string(),
                        scope: status.scope.raw(),
                        stored,
                    }
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".into())
            );
            return Ok(());
        }
        if statuses.is_empty() {
            terminal::say("No keys yet. Add one with: keynook add NAME");
            return Ok(());
        }
        let name_width = statuses
            .iter()
            .map(|s| s.name.as_str().len())
            .max()
            .unwrap_or(0);
        let mut stored: Vec<(String, Style)> = statuses.iter().map(stored_text).collect();
        if self.show {
            // Read the values only now, and only for keys that have one.
            let present: Vec<KeyName> = statuses
                .iter()
                .filter(|s| matches!(s.stored, Stored::Found(_)))
                .map(|s| s.name.clone())
                .collect();
            let values: std::collections::HashMap<KeyName, String> = context
                .vault
                .look_up(&present)
                .into_iter()
                .filter_map(|l| match l.result {
                    keynook_core::vault::LookupResult::Found(value) => {
                        Some((l.name, value.exposed().to_owned()))
                    }
                    _ => None,
                })
                .collect();
            for (status, slot) in statuses.iter().zip(stored.iter_mut()) {
                if let Some(value) = values.get(&status.name) {
                    *slot = (value.clone(), Style::Bold);
                }
            }
        }
        let stored_width = stored
            .iter()
            .map(|(text, _)| text.chars().count())
            .max()
            .unwrap_or(0);
        let gives_apps = context.vault.gives_apps_keys();
        for (status, (value, style)) in statuses.iter().zip(&stored) {
            let (place, place_style) = place_text(status, gives_apps);
            let padding = stored_width - value.chars().count();
            println!(
                "{}  {}{}  {}",
                out(
                    &format!("{:name_width$}", status.name.as_str()),
                    Style::Bold
                ),
                out(value, *style),
                " ".repeat(padding),
                out(place, place_style)
            );
        }
        if statuses.iter().any(KeyStatus::needs_publish) {
            terminal::dim("Run keynook publish so apps you open get exactly the keys they should.");
        }
        Ok(())
    }
}

fn stored_text(status: &KeyStatus) -> (String, Style) {
    match &status.stored {
        Stored::Found(hint) => (hint.text(), Style::Dim),
        Stored::Missing => ("no value".into(), Style::Red),
        Stored::Failed(_) => ("unreadable".into(), Style::Red),
    }
}

/// Where the key goes, and whether the login session matches.
fn place_text(status: &KeyStatus, gives_apps: bool) -> (&'static str, Style) {
    if matches!(status.session, SessionState::Unknown(_)) {
        return ("apps unknown", Style::Yellow);
    }
    match status.scope {
        KeyScope::Everywhere if !gives_apps => ("every shell", Style::Green),
        KeyScope::Everywhere => match status.session {
            SessionState::Current => ("shells and apps", Style::Green),
            SessionState::Stale => ("out of date in apps", Style::Yellow),
            _ => ("not in apps yet", Style::Yellow),
        },
        KeyScope::Shells if status.needs_publish() => ("shells only, still in apps", Style::Yellow),
        KeyScope::Shells => ("shells only", Style::Dim),
        KeyScope::OnDemand if status.needs_publish() => ("on demand, still in apps", Style::Yellow),
        KeyScope::OnDemand => ("on demand", Style::Dim),
    }
}

/// Store a new key in the secret store and give it to your shells and apps.
///
/// Keynook asks for the value with your typing hidden. You can also pipe it in
/// (pbpaste | keynook add NAME) or take it from the clipboard with --paste.
///
/// --scope shells keeps the key out of apps; --scope on-demand gives it only to commands that name
/// it, like keynook run --only NAME.
///
/// --profile prod stores the prod value of NAME as NAME_PROD and puts it in the prod profile
/// (made if you have none of that name), kept to commands that name it unless --scope says
/// otherwise. Programs still read NAME: with prod on, NAME_PROD fills it. A key only joins a
/// profile this way, or with keynook profiles put; its name alone never puts it in one.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Add {
    /// The environment variable to set, like OPENAI_API_KEY.
    name: String,
    /// Where the key goes: everywhere (the default), shells, or on-demand (the default with --profile).
    #[arg(long, value_parser = parse_scope)]
    scope: Option<KeyScope>,
    /// Store the value for this profile, like prod, as NAME_PROD, in that profile.
    #[arg(long)]
    profile: Option<String>,
    #[command(flatten)]
    input: ValueInput,
}

pub fn parse_scope(raw: &str) -> Result<KeyScope, String> {
    raw.parse()
        .map_err(|()| "use everywhere, shells or on-demand".to_owned())
}

impl Add {
    pub fn run(&self) -> Outcome {
        let name = key_name(&self.name)?;
        let profile = self.profile.as_deref().map(Profile::new).transpose()?;
        let scope = self.scope.unwrap_or(if profile.is_none() {
            KeyScope::Everywhere
        } else {
            KeyScope::OnDemand
        });
        let context = Context::current();
        let Some(profile) = profile else {
            // Check before asking, so nobody pastes a key only to hear the name is taken.
            context.vault.require_unregistered(&name)?;
            let value = self.input.read(&name)?;
            let publication = context.vault.add(&name, &value, scope)?;
            terminal::say(&format!("Added {name} ({}).", value.hint()));
            report_publication(&publication);
            return Ok(());
        };
        let key = profile.variant(&name).ok_or_else(|| {
            KeynookError::new(format!(
                "{name}{} isn't a name Keynook can store.",
                profile.suffix()
            ))
        })?;
        context.vault.require_unregistered(&key)?;
        let book = context.vault.profile_book()?;
        if let Some(other) = book.key_for(&name, &profile) {
            return Err(KeynookError::with_hint(
                format!("{other} already fills {name} in {profile}."),
                format!("Change its value with: keynook set {name} --profile {profile}"),
            )
            .into());
        }
        let made = !book.has(&profile);
        let value = self.input.read(&key)?;
        let (key, publication) = context
            .vault
            .add_to_profile(&name, &profile, &value, scope)?;
        if made {
            terminal::say(&format!("Made the profile {profile}."));
        }
        terminal::say(&format!(
            "Added {key}, the {profile} value of {name} ({}).",
            value.hint()
        ));
        report_publication(&publication);
        Ok(())
    }
}

/// Replace a key's value. Takes the value the same ways as add: a hidden prompt, a pipe or --paste.
#[derive(clap::Args, Debug)]
pub struct Set {
    /// The key to change.
    name: String,
    /// Change the value NAME has in this profile, like prod.
    #[arg(long)]
    profile: Option<String>,
    #[command(flatten)]
    input: ValueInput,
}

impl Set {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let name = match self.profile.as_deref() {
            None => key_name(&self.name)?,
            Some(raw) => {
                let base = key_name(&self.name)?;
                let profile = Profile::new(raw)?;
                let book = context.vault.profile_book()?;
                book.key_for(&base, &profile).cloned().ok_or_else(|| {
                    KeynookError::with_hint(
                        format!("{base} has no {profile} value."),
                        format!("Add one with: keynook add {base} --profile {profile}"),
                    )
                })?
            }
        };
        context.vault.require_registered(&name)?;
        let value = self.input.read(&name)?;
        let publication = context.vault.update(&name, &value)?;
        terminal::say(&format!("Updated {name} ({}).", value.hint()));
        report_publication(&publication);
        Ok(())
    }
}

/// Show or change where a key goes.
///
///   everywhere  every shell, and every app opened from now on (the default)
///   shells      shells only; the key never enters the login session, so apps don't get it
///   on-demand   only commands that name it: keynook run --only NAME, get, copy, env --only NAME
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Scope {
    /// The key.
    name: String,
    /// everywhere, shells or on-demand. Leave it out to show the current scope.
    #[arg(value_parser = parse_scope)]
    scope: Option<KeyScope>,
}

impl Scope {
    pub fn run(&self) -> Outcome {
        let name = key_name(&self.name)?;
        let context = Context::current();
        let Some(scope) = self.scope else {
            println!("{}", context.vault.scope(&name)?);
            return Ok(());
        };
        let publication = context.vault.set_scope(scope, &name)?;
        terminal::say(&match scope {
            KeyScope::Everywhere => format!("{name} now goes to every shell and app."),
            KeyScope::Shells => format!("{name} now goes to shells only."),
            KeyScope::OnDemand => format!("{name} now goes only to commands that name it."),
        });
        match publication {
            Publication::Failed(_) => report_publication(&publication),
            _ if !scope.reaches_apps() && context.vault.gives_apps_keys() => terminal::say(
                "Apps already running keep the copy they started with; restart them to drop it.",
            ),
            _ => report_publication(&publication),
        }
        Ok(())
    }
}

/// Give a key a new name, keeping its value.
#[derive(clap::Args, Debug)]
pub struct Rename {
    /// The current name.
    old: String,
    /// The new name.
    new: String,
}

impl Rename {
    pub fn run(&self) -> Outcome {
        let (old, new) = (key_name(&self.old)?, key_name(&self.new)?);
        let publication = Context::current().vault.rename(&old, &new)?;
        terminal::say(&format!("Renamed {old} to {new}."));
        report_publication(&publication);
        Ok(())
    }
}

/// Delete a key from the secret store and from apps.
#[derive(clap::Args, Debug)]
pub struct Remove {
    /// The key to delete.
    name: String,
    /// Don't ask for confirmation.
    #[arg(short, long)]
    yes: bool,
}

impl Remove {
    pub fn run(&self) -> Outcome {
        let name = key_name(&self.name)?;
        let context = Context::current();
        context.vault.require_registered(&name)?;
        if !self.yes {
            if !terminal::stdin_is_terminal() {
                return Err(Failure::usage(format!(
                    "Pass --yes to remove {name} without a prompt."
                )));
            }
            let place = context.platform.store_name;
            if !terminal::confirm(&format!(
                "Delete {name} from the {place}? This can't be undone."
            )) {
                terminal::say(&format!("Kept {name}."));
                return Ok(());
            }
        }
        let removal = context.vault.remove(&name)?;
        terminal::say(&if removal.had_value {
            format!("Removed {name}.")
        } else {
            format!("Removed {name}; it had no value stored.")
        });
        if let Publication::Failed(error) = removal.session {
            terminal::warn(&format!(
                "Apps may still get the old value: {}",
                error.message
            ));
        }
        Ok(())
    }
}

/// Add keys from a .env, .json or .csv file, or a shell startup file.
///
/// The extension picks the format: .json for {"NAME": "value"} or a list of name and value objects,
/// .csv for name,value rows (a header row may name the columns), anything else NAME=value lines,
/// with or without export. Keys already in Keynook keep their value. The file isn't changed: once
/// keynook list shows the keys, delete it or the values in it.
///
///   keynook import .env
///   keynook import keys.json
///   keynook import ~/.zshrc --only OPENAI_API_KEY
///   op read op://vault/item/env | keynook import -
///
/// Values that need a shell to work out, such as $HOME or $(command), are skipped and named.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Import {
    /// The file to read, or - for standard input.
    file: String,
    /// Import only this key. Repeat it for more.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Where the imported keys go: everywhere, shells or on-demand.
    #[arg(long, value_parser = parse_scope, default_value = "everywhere")]
    scope: KeyScope,
    /// Show what would be imported without changing anything.
    #[arg(long)]
    dry_run: bool,
}

/// `~/x` with the home folder in place of `~`.
pub fn expand_tilde(path: &str) -> std::path::PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None if path == "~" => std::env::home_dir().unwrap_or_default(),
        None => std::path::PathBuf::from(path),
    }
}

impl Import {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let text = if self.file == "-" {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|e| KeynookError::new(format!("Couldn't read standard input: {e}")))?;
            text
        } else {
            std::fs::read_to_string(expand_tilde(&self.file))
                .map_err(|e| KeynookError::new(format!("Couldn't read {}: {e}", self.file)))?
        };
        let names: Option<Vec<KeyName>> = if self.only.is_empty() {
            None
        } else {
            Some(
                self.only
                    .iter()
                    .map(|n| key_name(n))
                    .collect::<Result<_, _>>()?,
            )
        };
        let format = if self.file == "-" {
            KeyFileFormat::Dotenv
        } else {
            KeyFileFormat::of(&self.file)
        };
        let report = context.vault.import_lines(
            &format.parse(&text),
            names.as_deref(),
            self.scope,
            self.dry_run,
        )?;
        let list = |names: &[KeyName]| {
            names
                .iter()
                .map(KeyName::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !report.imported.is_empty() {
            println!(
                "{}: {}",
                if self.dry_run {
                    "Would import"
                } else {
                    "Imported"
                },
                list(&report.imported)
            );
        }
        if !report.already_in_keynook.is_empty() {
            println!(
                "Already in Keynook, kept as they are: {}",
                list(&report.already_in_keynook)
            );
        }
        for skipped in &report.skipped {
            let subject = match &skipped.name {
                Some(name) => format!("{name} on line {}", skipped.line),
                None => format!("Line {}", skipped.line),
            };
            terminal::warn(&format!("Skipped {subject}: {}", skipped.reason));
        }
        for name in &report.not_found {
            terminal::warn(&format!("No line sets {name}."));
        }
        for failure in &report.failed {
            terminal::warn(&format!("{}: {}", failure.name, failure.error.message));
        }
        if report.imported.is_empty() && report.failed.is_empty() {
            println!("Nothing to import.");
        } else if !self.dry_run && self.file != "-" {
            terminal::say(&format!(
                "{} still holds the values. Delete them from it once keynook list shows the keys.",
                self.file
            ));
        }
        if !report.failed.is_empty() || !report.not_found.is_empty() {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}
