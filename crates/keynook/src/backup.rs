//! `keynook backup` and `keynook restore`: every key in one encrypted file.

use std::path::{Path, PathBuf};

use keynook_core::backup;
use keynook_core::{KeynookError, SecretValue};

use crate::context::Context;
use crate::terminal;
use crate::{Failure, Outcome};

/// Save every key in one encrypted file, to restore on this or another computer.
///
/// Holds your keys, every project profile's values, which keys are shared and what you
/// set for each project, locked with a passphrase you choose. It's an age file, so
/// `age -d` opens it too, without Keynook. It goes in your Downloads folder unless --to
/// says where. Without a terminal, as when a coding agent runs it, a system dialog asks you
/// for the passphrase, so the program that ran it never sees it.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Backup {
    /// Where to save it, instead of your Downloads folder.
    #[arg(long, value_name = "FILE")]
    to: Option<PathBuf>,
}

impl Backup {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        save(&context, self.to.clone()).map(|_| ())
    }
}

/// Makes a backup after the person approves and chooses a passphrase. Returns where it went.
pub fn save(context: &Context, to: Option<PathBuf>) -> Result<PathBuf, Failure> {
    context.confirm_person("save every key to an encrypted backup")?;
    let file = match to {
        Some(file) => file,
        None => default_file(context),
    };
    let passphrase = new_passphrase()?;
    terminal::dim("Encrypting…");
    terminal::say(&write(context, &file, &passphrase)?);
    terminal::dim(
        "Keep the passphrase somewhere safe: without it, nobody can open the file, Keynook included.",
    );
    Ok(file)
}

/// Makes a backup from the full-screen view, where the person typed the passphrase, after
/// they approve. Says where it went.
pub fn save_from_view(context: &Context, passphrase: &SecretValue) -> Result<String, KeynookError> {
    context.confirm_person("save every key to an encrypted backup")?;
    let file = default_file(context);
    let saved = write(context, &file, passphrase.exposed())?;
    Ok(format!("{saved}. Keep the passphrase safe."))
}

/// Encrypts every key with `passphrase` into `file`, and says what it saved where.
fn write(context: &Context, file: &Path, passphrase: &str) -> Result<String, KeynookError> {
    let contents = backup::collect(&context.keynook)?;
    let data = backup::encrypt(&contents, passphrase, backup::WORK_FACTOR)?;
    backup::save(file, &data)?;
    Ok(format!(
        "Saved {} keys and {} profile values to {}",
        contents.keys.len(),
        contents.environment_values.len(),
        context.display(file)
    ))
}

/// `~/Downloads/Keynook KEYS (DO NOT TOUCH BACKUP) <date>.age`, numbered when one exists.
fn default_file(context: &Context) -> PathBuf {
    let home = &context.environment.home;
    let downloads = home.join("Downloads");
    let folder = if downloads.is_dir() {
        downloads
    } else {
        home.clone()
    };
    let date = time::OffsetDateTime::now_utc().date();
    let base = format!("Keynook KEYS (DO NOT TOUCH BACKUP) {date}");
    let mut file = folder.join(format!("{base}.age"));
    let mut number = 2;
    while file.exists() {
        file = folder.join(format!("{base} {number}.age"));
        number += 1;
    }
    file
}

fn new_passphrase() -> Result<String, Failure> {
    if !at_terminal() {
        return new_passphrase_in_dialog();
    }
    for _ in 0..3 {
        let Some(first) =
            terminal::read_hidden("Passphrase for the backup (10 characters or more): ")
        else {
            return Err(Failure::Exit(1));
        };
        if first.chars().count() < 10 {
            terminal::warn("That's shorter than 10 characters; try a longer one.");
            continue;
        }
        let Some(again) = terminal::read_hidden("The same passphrase again: ") else {
            return Err(Failure::Exit(1));
        };
        if again == first {
            return Ok(first);
        }
        terminal::warn("They don't match; try again.");
    }
    Err(KeynookError::new("No passphrase chosen; nothing was saved.").into())
}

/// The passphrase for a new backup, from system dialogs: typed twice, 10 characters or more.
fn new_passphrase_in_dialog() -> Result<String, Failure> {
    let mut ask = "Choose a passphrase for the Keynook backup, 10 characters or more. You need it to restore the backup; nobody can open it without.";
    for _ in 0..3 {
        let first = in_dialog(ask)?;
        if first.chars().count() < 10 {
            ask = "That was shorter than 10 characters. Choose a longer passphrase for the Keynook backup.";
            continue;
        }
        if in_dialog("Type the same passphrase again.")? == first {
            return Ok(first);
        }
        ask = "The two didn't match. Choose a passphrase for the Keynook backup again.";
    }
    Err(KeynookError::new("No passphrase chosen; nothing was saved.").into())
}

/// Hidden text from a system dialog, for when no one is at a terminal.
fn in_dialog(message: &str) -> Result<String, KeynookError> {
    crate::input::ask_hidden(message, "Keynook backup", "OK").map_err(|error| match error {
        crate::input::Asked::Cancelled => KeynookError::new("Cancelled; nothing changed."),
        crate::input::Asked::NoDesktop => KeynookError::with_hint(
            "A backup needs its passphrase from you, and there's no terminal or desktop to ask in.",
            "Run it in your own terminal.",
        ),
        crate::input::Asked::Failed(error) => error,
    })
}

fn at_terminal() -> bool {
    terminal::stdin_is_terminal() && terminal::is_terminal(terminal::Stream::Out)
}

/// Put back the keys from a backup made with keynook backup.
///
/// Keys, profile values, shared keys and project settings come back. A key that is
/// already stored with another value keeps the value it has now, and is listed. Without a
/// terminal, a system dialog asks you for the passphrase.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Restore {
    file: PathBuf,
}

impl Restore {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let data = read(&self.file)?;
        let mut contents = None;
        let mut ask = "The Keynook backup's passphrase:";
        for _ in 0..3 {
            let passphrase = if at_terminal() {
                let Some(typed) = terminal::read_hidden("The backup's passphrase: ") else {
                    return Err(Failure::Exit(1));
                };
                typed
            } else {
                in_dialog(ask)?
            };
            match backup::decrypt(&data, &passphrase) {
                Ok(opened) => {
                    contents = Some(opened);
                    break;
                }
                Err(error) => {
                    terminal::warn(&error.message);
                    ask = "That passphrase didn't open the backup. Try again:";
                }
            }
        }
        let Some(contents) = contents else {
            return Err(Failure::Exit(1));
        };
        let restored = backup::restore(&context.keynook, &contents)?;
        terminal::say(&format!(
            "Restored {} keys and values; {} were there already; {} projects.",
            restored.added, restored.same, restored.projects
        ));
        if !restored.kept.is_empty() {
            terminal::warn(&format!(
                "Kept the value you have now for: {}",
                restored.kept.join(", ")
            ));
        }
        if restored.shared_changed {
            return crate::share::report(&crate::share::sync(&context, &[]));
        }
        Ok(())
    }
}

fn read(file: &Path) -> Result<Vec<u8>, KeynookError> {
    std::fs::read(file)
        .map_err(|error| KeynookError::new(format!("Couldn't read {}: {error}", file.display())))
}
