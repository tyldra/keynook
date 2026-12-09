//! `keynook scan`: plain-text keys, moved into the secret store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use keynook_core::KeyName;
use keynook_core::scan::{self, Finding, Place};

use crate::context::Context;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Find keys written in plain text and move them into your secret store.
///
/// Looks in the project here (.env and similar files), your shell's startup files and its
/// history. Each one found is stored, then its line is deleted from the file. A key you
/// already have with another value is left for you to decide. Keys from the startup files
/// and history are shared with every new terminal and app, as new keys are; a project's stay
/// with that project, through keynook run.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Scan {
    /// Move everything found without asking about each.
    #[arg(long, short)]
    yes: bool,
    /// Only list what's found.
    #[arg(long)]
    list: bool,
}

impl Scan {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let zdotdir = std::env::var("ZDOTDIR").ok();
        let files = scan::shell_files(&context.environment.home, zdotdir.as_deref());
        let findings = scan::scan(Some(&project.root), &files);
        if findings.is_empty() {
            terminal::say("No keys in plain text found.");
            return Ok(());
        }
        let interactive = terminal::stdin_is_terminal();
        if self.list || (!self.yes && !interactive) {
            for finding in &findings {
                let into = finding
                    .environment
                    .as_ref()
                    .map(|environment| format!(" → {environment}"))
                    .unwrap_or_default();
                println!(
                    "{}  {}",
                    finding.name,
                    terminal::out(
                        &format!("{}:{}{into}", context.display(&finding.file), finding.line),
                        Style::Dim
                    )
                );
            }
            if !self.list {
                terminal::dim("Move them into your secret store with: keynook scan --yes");
            }
            return Ok(());
        }
        let mut lines: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        let (mut moved, mut kept) = (0, 0);
        let mut to_share = BTreeSet::new();
        for finding in &findings {
            let place = format!("{}:{}", context.display(&finding.file), finding.line);
            let into = finding
                .environment
                .as_ref()
                .map(|environment| format!(" into {environment}"))
                .unwrap_or_default();
            if !self.yes
                && !terminal::confirm(&format!("Move {} from {place}{into}?", finding.name))
            {
                kept += 1;
                continue;
            }
            match take(&context, finding) {
                Ok(true) => {
                    lines
                        .entry(finding.file.clone())
                        .or_default()
                        .push(finding.line);
                    moved += 1;
                    if finding.place != Place::Project {
                        to_share.insert(finding.name.clone());
                    }
                }
                Ok(false) => {
                    terminal::warn(&format!(
                        "{} is already stored with another value; left {place} as it is.",
                        finding.name
                    ));
                    kept += 1;
                }
                Err(error) => {
                    terminal::warn(&error.message);
                    kept += 1;
                }
            }
        }
        for (file, numbers) in &lines {
            scan::remove_lines(file, numbers)?;
        }
        terminal::say(&format!(
            "Moved {moved} into the {}.",
            context.keynook.store_name
        ));
        if !share_all(&context, to_share) {
            kept += 1;
        }
        if findings
            .iter()
            .any(|f| f.place == Place::History && lines.contains_key(&f.file))
        {
            terminal::dim(
                "Open shells keep their own history in memory; close them so they don't write it back.",
            );
        }
        if kept > 0 {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}

/// Shares keys moved out of the shell's own files, which every terminal had before, so they
/// still do. Asks once for all of them. False when they couldn't be shared.
fn share_all(context: &Context, names: BTreeSet<KeyName>) -> bool {
    let file = context.keynook.shared_keys();
    let mut shared = file.load();
    let new: Vec<KeyName> = names
        .into_iter()
        .filter(|name| !shared.contains(name))
        .collect();
    if new.is_empty() {
        return true;
    }
    let listed = new
        .iter()
        .map(KeyName::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let shared_now = context
        .confirm_person(&format!("share {listed} with every program"))
        .and_then(|()| {
            shared.extend(new.iter().cloned());
            file.save(&shared)
        });
    if let Err(error) = shared_now {
        terminal::warn(&format!("Kept {listed} private: {}", error.message));
        terminal::dim("Share them later with: keynook share NAME");
        return false;
    }
    let applied = crate::share::sync(context, &[]);
    for problem in &applied.problems {
        terminal::warn(problem);
    }
    terminal::say(&format!(
        "Shared {listed}; new terminals and apps get them, as they did from your startup files."
    ));
    applied.problems.is_empty()
}

/// Stores a finding's value. True when the store now has it (stored or already the same);
/// false when another value is stored under that name.
fn take(context: &Context, finding: &Finding) -> Result<bool, keynook_core::KeynookError> {
    let value = scan::value_of(finding)?;
    if let Some(environment) = &finding.environment {
        let project = context.project_here()?;
        return match context
            .keynook
            .environment_value(&project, environment, &finding.name)?
        {
            Some(stored) => Ok(stored == value),
            None => {
                context.keynook.add_to_environment(
                    &project,
                    environment,
                    &finding.name,
                    &value,
                    false,
                )?;
                Ok(true)
            }
        };
    }
    match context.keynook.value(&finding.name)? {
        Some(stored) if stored == value => {}
        Some(_) => return Ok(false),
        None => context.keynook.add(&finding.name, &value, false)?,
    }
    // A value moved out of the project's files is still a name the project reads.
    if finding.place == Place::Project {
        let project = context.project_here()?;
        context.keynook.need(&project, &finding.name, true)?;
    }
    Ok(true)
}
