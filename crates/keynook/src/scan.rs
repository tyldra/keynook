//! `keynook scan`: plain-text keys, moved into the secret store.

use std::collections::BTreeMap;
use std::path::PathBuf;

use keynook_core::scan::{self, Finding, Place};

use crate::context::Context;
use crate::terminal::{self, Style};
use crate::{Failure, Outcome};

/// Find keys written in plain text and move them into your secret store.
///
/// Looks in the project here (.env and similar files), your shell's startup files and its
/// history. Each one found is stored, then its line is deleted from the file. A key you
/// already have with another value is left for you to decide.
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
                println!(
                    "{}  {}",
                    finding.name,
                    terminal::out(
                        &format!("{}:{}", context.display(&finding.file), finding.line),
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
        for finding in &findings {
            let place = format!("{}:{}", context.display(&finding.file), finding.line);
            if !self.yes && !terminal::confirm(&format!("Move {} from {place}?", finding.name)) {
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

/// Stores a finding's value. True when the store now has it (stored or already the same);
/// false when another value is stored under that name.
fn take(context: &Context, finding: &Finding) -> Result<bool, keynook_core::KeynookError> {
    let value = scan::value_of(finding)?;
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
