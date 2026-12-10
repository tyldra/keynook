//! Setting Keynook up for agents, checking it, updating it, cleaning up after older
//! versions, and removing it.

use std::collections::BTreeSet;
use std::path::Path;

use keynook_core::legacy;
use keynook_core::platform::command::SystemCommandRunner;
use keynook_core::skills::{Installer, Outcome as SkillOutcome, State as SkillState};
use keynook_core::updates::{Installation, UpdateStore, is_newer};
use keynook_core::upgrade::Upgrade;
use keynook_core::{KeyName, KeynookError, scan};
use time::OffsetDateTime;

use crate::context::{Context, VERSION};
use crate::terminal::{self, Style};
use crate::{Failure, Outcome, installers, updates};

/// Removes what older versions left, once per new version, before any command. Says nothing
/// unless something failed; a failed step runs again next time.
pub fn upgrade_if_due(context: &Context) {
    let zdotdir = std::env::var("ZDOTDIR").ok();
    let runner = SystemCommandRunner;
    let upgrade = Upgrade {
        environment: &context.environment,
        version: VERSION,
        zdotdir: zdotdir.as_deref(),
        executable: &context.executable,
        runner: &runner,
    };
    if !upgrade.due() {
        return;
    }
    let moved = upgrade.run(|| stored(context));
    for problem in &moved.problems {
        terminal::warn(&format!("cleaning up after the last version: {problem}"));
    }
}

fn stored(context: &Context) -> BTreeSet<KeyName> {
    context
        .keynook
        .keys()
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// Teach the coding agents on this computer to use Keynook.
///
/// Writes one skill for the agents that are installed (Claude Code, Codex, Cursor, Gemini
/// CLI and others). With a shared ~/.agents/skills folder it goes there once, and agents
/// that don't read that folder get a link. Nothing is made for agents you don't have, and
/// a keynook skill you wrote yourself is left alone.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Setup {}

impl Setup {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let installer = Installer::new(
            &context.environment.home,
            &context.environment.config_directory,
        );
        for outcome in installer.install()? {
            match outcome {
                SkillOutcome::Wrote { path, agents } => {
                    let readers = if agents.is_empty() {
                        String::new()
                    } else {
                        format!(" for {}", agents.join(", "))
                    };
                    terminal::say(&format!(
                        "Wrote the skill to {}{readers}.",
                        context.display(&path)
                    ));
                }
                SkillOutcome::Linked { path, agent } => {
                    terminal::say(&format!(
                        "Linked it for {agent}: {}",
                        context.display(&path)
                    ));
                }
                SkillOutcome::Skipped { path, agent } => terminal::warn(&format!(
                    "Left {} alone for {agent}: Keynook didn't write it.",
                    context.display(&path)
                )),
                SkillOutcome::NoAgents => {
                    terminal::say("No coding agents found on this computer; nothing to set up.")
                }
            }
        }
        if context.keynook.keys()?.is_empty() {
            terminal::say(
                "Next: add a key with keynook add NAME, or bring in the ones in .env files with keynook scan.",
            );
        }
        Ok(())
    }
}

/// Writes the agent skill from the full-screen view, and says in a few words for whom.
pub fn set_up_agents(context: &Context) -> Result<String, KeynookError> {
    let installer = Installer::new(
        &context.environment.home,
        &context.environment.config_directory,
    );
    let mut agents: Vec<&str> = Vec::new();
    for outcome in installer.install()? {
        match outcome {
            SkillOutcome::Wrote { agents: wrote, .. } => agents.extend(wrote),
            SkillOutcome::Linked { agent, .. } => agents.push(agent),
            SkillOutcome::Skipped { .. } => {}
            SkillOutcome::NoAgents => return Ok("no coding agents found".into()),
        }
    }
    Ok(if agents.is_empty() {
        "done".into()
    } else {
        format!("done for {}", agents.join(", "))
    })
}

/// Check the secret store, approval, plain-text keys, the agent skill and leftovers.
#[derive(clap::Args, Debug)]
pub struct Doctor {}

impl Doctor {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let mut problems = 0;
        let good = |text: &str| println!("{} {text}", terminal::out("●", Style::Green));
        let mut bad = |text: &str, fix: &str| {
            problems += 1;
            println!("{} {text}", terminal::out("○", Style::Yellow));
            println!("  {}", terminal::out(fix, Style::Dim));
        };
        match context.keynook.keys() {
            Ok(keys) => good(&format!(
                "The {} answers: {} keys.",
                context.keynook.store_name,
                keys.len()
            )),
            Err(error) => bad(&error.message, error.hint.as_deref().unwrap_or("")),
        }
        let settings = context.keynook.settings();
        if settings.approval {
            good(&format!(
                "Projects ask before reading keys; one approval lasts {}.",
                keynook_core::approval::duration_text(settings.grant_minutes)
            ));
        } else {
            good(
                "Approval is off: commands started with keynook run get their keys without asking. To be asked first: keynook settings approval on",
            );
        }
        let project = context.project_here()?;
        let zdotdir = std::env::var("ZDOTDIR").ok();
        let findings = scan::scan(
            Some(&project.root),
            &scan::shell_files(&context.environment.home, zdotdir.as_deref()),
        );
        if findings.is_empty() {
            good("No keys in plain text in this project or your shell files.");
        } else {
            bad(
                &format!("{} keys sit in plain text.", findings.len()),
                "See and move them: keynook scan",
            );
        }
        let installer = Installer::new(
            &context.environment.home,
            &context.environment.config_directory,
        );
        let agents = installer.installed();
        match installer.state() {
            _ if agents.is_empty() => good("No coding agents installed."),
            SkillState::Current => good("Coding agents have this version's keynook skill."),
            SkillState::Theirs => {
                good("Coding agents have a keynook skill you wrote; Keynook leaves it alone.")
            }
            SkillState::Outdated => bad(
                "Coding agents have the keynook skill from an older version.",
                "Update it: keynook setup",
            ),
            SkillState::Missing => bad(
                "Coding agents don't know about Keynook yet.",
                "Set them up: keynook setup",
            ),
        }
        let served: Vec<(std::path::PathBuf, keynook_core::project::ProjectEntry)> = context
            .keynook
            .projects()
            .all()
            .into_iter()
            .filter(|(_, entry)| entry.files)
            .filter_map(|(_, entry)| Some((entry.root.clone()?, entry)))
            .collect();
        if !served.is_empty() {
            let names: Vec<String> = served
                .iter()
                .map(|(root, _)| context.display(root))
                .collect();
            let preview =
                context.environment.is_preview() && !context.environment.home_is_stand_in();
            let running = if preview {
                None
            } else {
                keynook_core::env_files::service_running(&context.environment, &SystemCommandRunner)
            };
            // A server answering them keeps a pipe at each file it serves.
            let unserved: Vec<String> = served
                .iter()
                .filter(|(root, entry)| {
                    let kept = keynook_core::env_files::real_files(root, entry);
                    keynook_core::env_files::files(entry)
                        .iter()
                        .filter(|(file, _)| !kept.contains(file))
                        .any(|(file, _)| !keynook_core::env_files::is_pipe(&root.join(file)))
                })
                .map(|(root, _)| context.display(root))
                .collect();
            if running == Some(false) || !unserved.is_empty() {
                let which = if unserved.is_empty() {
                    &names
                } else {
                    &unserved
                };
                bad(
                    &format!(
                        "The .env files of {} aren't being served, so tools reading them find nothing.",
                        which.join(", ")
                    ),
                    "Start the server again: keynook env-file on, in one of those projects",
                );
            } else {
                good(&format!("Serving .env files for {}.", names.join(", ")));
            }
        }
        let leftovers = legacy::find(&context.environment, zdotdir.as_deref());
        if leftovers.is_empty() {
            good("Nothing left over from older versions.");
        } else {
            bad(
                &format!(
                    "Older versions left: {}.",
                    leftovers.summary(&context.environment).join("; ")
                ),
                "Any keynook command removes them; run keynook doctor again.",
            );
        }
        if problems > 0 {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}

/// Install the newest Keynook, the way this copy was installed.
///
/// Homebrew, Scoop, APT, DNF and APK copies update through their manager; a copy from the
/// install script or by hand replaces itself with a signed download. The new version then
/// removes whatever older versions left. KEYNOOK_NO_UPDATE_CHECK=1 turns checking off.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Update {
    /// Only say whether a newer version is out.
    #[arg(long)]
    check: bool,
    /// Install new versions by itself: on or off.
    #[arg(long, value_parser = ["on", "off"])]
    auto: Option<String>,
}

impl Update {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let store = UpdateStore::new(&context.environment.config_directory);
        let mut state = store.load();
        if let Some(auto) = &self.auto {
            state.automatic = auto == "on";
            state.automatic_chosen = true;
            store.save(&state)?;
            if !state.automatic {
                terminal::say(
                    "Automatic updates off. Keynook still tells you when a new version is out.",
                );
            } else if let Some(reason) = updates::installation(&context).no_automatic_updates() {
                terminal::say(&format!(
                    "Automatic updates on, but not for this copy. {reason}"
                ));
            } else {
                terminal::say("Automatic updates on: Keynook installs new versions by itself.");
            }
            return Ok(());
        }
        let release = updates::latest()?;
        state.record(&release, OffsetDateTime::now_utc());
        let _ = store.save(&state);
        let installation = updates::installation(&context);
        if !is_newer(&release.version, VERSION) {
            terminal::say(&format!("Keynook {VERSION} is the newest version."));
            return Ok(());
        }
        if self.check {
            terminal::say(&format!(
                "Keynook {} is out; you have {VERSION}. {}",
                release.version,
                installation.how_to_update()
            ));
            return Ok(());
        }
        updates::install_release(&release, &context)?;
        Ok(())
    }
}

/// Asks GitHub for the newest version now, as keynook update --check does, and says what
/// it found; the full-screen view's settings use it.
pub fn check_for_update(context: &Context) -> Result<String, KeynookError> {
    let store = UpdateStore::new(&context.environment.config_directory);
    let mut state = store.load();
    let release = updates::latest()?;
    state.record(&release, OffsetDateTime::now_utc());
    let _ = store.save(&state);
    if !is_newer(&release.version, VERSION) {
        return Ok(format!("Keynook {VERSION} is the newest version"));
    }
    Ok(format!(
        "Keynook {} is out; you have {VERSION}. {}",
        release.version,
        updates::installation(context).how_to_update()
    ))
}

/// Show news from the Keynook maintainers, such as steps after a change.
#[derive(clap::Args, Debug)]
pub struct News {}

impl News {
    pub fn run(&self) -> Outcome {
        let (config, remote) = updates::remote();
        let items = config.items_for(&remote, None);
        if items.is_empty() {
            println!("No news.");
            return Ok(());
        }
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                println!();
            }
            for line in item.lines() {
                println!("{line}");
            }
        }
        Ok(())
    }
}

/// Remove everything Keynook added, your keys included, then Keynook itself.
///
/// That is: every key in the secret store, the agent skill and its links, Keynook's folder
/// (projects, approvals, settings), whatever older versions left, and the program, through
/// the package manager that installed it. Your projects' files stay.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Uninstall {
    /// Don't ask first.
    #[arg(long, short)]
    yes: bool,
    /// Delete the keys without saving an encrypted backup first.
    #[arg(long)]
    no_backup: bool,
}

/// Whether uninstalling asks the system's prompt first: when no one is at a terminal, as
/// when a coding agent runs it, since it deletes every key. A preview copy deletes only
/// its own keys, so it doesn't ask.
fn asks_before_uninstall(at_terminal: bool, preview: bool) -> bool {
    !at_terminal && !preview
}

impl Uninstall {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if asks_before_uninstall(
            terminal::stdin_is_terminal(),
            context.environment.is_preview(),
        ) {
            context.confirm_always("uninstall Keynook and delete every key")?;
        }
        if !self.yes {
            if !terminal::stdin_is_terminal() {
                return Err(Failure::usage("Add --yes to uninstall without asking."));
            }
            let keys = context
                .keynook
                .store
                .stored_names()
                .map(|k| k.len())
                .unwrap_or(0);
            terminal::say(&format!(
                "This deletes your {keys} keys and profile values from the {}, the agent skill, Keynook's settings and Keynook itself.",
                context.keynook.store_name
            ));
            if !terminal::confirm("Uninstall Keynook?") {
                return Err(Failure::Exit(1));
            }
        }
        backup_first(&context, self.no_backup)?;
        let (done, problems) = uninstall(&context);
        for line in &done {
            println!("{line}");
        }
        for problem in &problems {
            terminal::warn(problem);
        }
        if problems.is_empty() {
            println!("Keynook is uninstalled.");
            return Ok(());
        }
        Err(Failure::Exit(1))
    }
}

/// Saves an encrypted backup before uninstall deletes the keys. Without a person at a
/// terminal to choose its passphrase, uninstall stops unless told --no-backup.
pub fn backup_first(context: &Context, no_backup: bool) -> Outcome {
    let anything = context
        .keynook
        .store
        .stored_names()
        .map(|names| !names.is_empty())
        .unwrap_or(false);
    if !anything {
        return Ok(());
    }
    if no_backup {
        return Ok(context.confirm_person("delete every key without a backup")?);
    }
    if !(terminal::stdin_is_terminal() && terminal::is_terminal(terminal::Stream::Out)) {
        return Err(KeynookError::with_hint(
            "Uninstalling deletes your keys, so Keynook saves an encrypted backup first, which needs you at a terminal for its passphrase.",
            "Run keynook uninstall in your own terminal, or add --no-backup to delete them without one.",
        )
        .into());
    }
    terminal::say("First, an encrypted backup of every key, in case you want them back.");
    crate::backup::save(context, None).map(|_| ())
}

/// Every step goes on when one before it fails; the failures are reported.
pub fn uninstall(context: &Context) -> (Vec<String>, Vec<String>) {
    let mut done = Vec::new();
    let mut problems = Vec::new();
    let preview = context.environment.is_preview();

    // What older versions left, the same list updates remove.
    let zdotdir = std::env::var("ZDOTDIR").ok();
    let leftovers = legacy::find(&context.environment, zdotdir.as_deref());
    if !leftovers.is_empty() {
        let moved = legacy::migrate(
            &context.environment,
            &leftovers,
            &BTreeSet::new(),
            &SystemCommandRunner,
        );
        done.extend(
            moved
                .done
                .into_iter()
                .filter(|line| !line.starts_with("Kept the project")),
        );
        problems.extend(moved.problems);
    }
    // Shared keys and project shells: the startup-file block, the login item and the
    // login session. The block stays while any project's shells load its keys, so that
    // list goes first.
    let shells = keynook_core::shells::any(&context.environment);
    if let Err(error) = keynook_core::shells::write(&context.environment, &[]) {
        problems.push(error.message);
    }
    let shared: Vec<KeyName> = context.keynook.shared_keys().load().into_iter().collect();
    let file = context.keynook.shared_keys();
    if (shells || !shared.is_empty()) && file.save(&Default::default()).is_ok() {
        let taken_down = crate::share::sync(context, &shared);
        done.extend(taken_down.done);
        problems.extend(taken_down.problems);
    }
    // Profiles served as .env files: the server removes its pipes as it stops; any left go too.
    let served: Vec<_> = context
        .keynook
        .projects()
        .all()
        .into_iter()
        .filter(|(_, entry)| entry.files)
        .collect();
    if let Err(error) = keynook_core::env_files::write_list(&context.environment, "") {
        problems.push(error.message);
    }
    if !preview || context.environment.home_is_stand_in() {
        problems.extend(keynook_core::env_files::stop_service(
            &context.environment,
            &SystemCommandRunner,
        ));
    }
    if !served.is_empty() {
        for (_, entry) in &served {
            if let Some(root) = &entry.root {
                keynook_core::env_files::remove_pipes(root, entry);
            }
        }
        done.push("Stopped serving profiles as .env files and removed their pipes.".into());
    }
    let installer = Installer::new(
        &context.environment.home,
        &context.environment.config_directory,
    );
    match installer.uninstall() {
        Ok(removed) if !removed.is_empty() => done.push("Removed the agent skill.".into()),
        Ok(_) => {}
        Err(error) => problems.push(error.message),
    }
    match context.keynook.store.stored_names() {
        Ok(names) => {
            let mut removed = 0;
            for name in names.iter().filter_map(|n| KeyName::new(n).ok()) {
                match context.keynook.remove(&name) {
                    Ok(true) => removed += 1,
                    Ok(false) => {}
                    Err(error) => problems.push(error.message),
                }
            }
            if removed > 0 {
                done.push(format!(
                    "Deleted {removed} keys from the {}.",
                    context.keynook.store_name
                ));
            }
            match context.keynook.remove_environment_values() {
                Ok(0) => {}
                Ok(gone) => done.push(format!(
                    "Deleted {gone} project profile values from the {}.",
                    context.keynook.store_name
                )),
                Err(error) => problems.push(error.message),
            }
        }
        // Without a store (a container, a server) Keynook couldn't have stored a key there,
        // as 0.x also assumed. Said, so a locked keyring isn't passed over in silence.
        Err(error) => terminal::warn(&format!(
            "{} Any keys left in it stay; delete items named {}.NAME there.",
            error.message, context.environment.service_prefix
        )),
    }
    let folder = &context.environment.config_directory;
    let installation = updates::installation(context);
    if folder.exists() {
        match std::fs::remove_dir_all(folder) {
            Ok(()) => done.push(format!("Removed {}.", context.display(folder))),
            Err(error) => problems.push(format!(
                "Couldn't remove {}: {error}",
                context.display(folder)
            )),
        }
    }
    if preview {
        done.push(format!(
            "Left the program: this copy ({}) is a preview.",
            context.environment.service_prefix
        ));
        return (done, problems);
    }
    let program = match installation {
        Installation::Script(binary) | Installation::Manual(binary) => {
            remove_program(&binary).map(|()| format!("Deleted {}.", binary.display()))
        }
        installation => installers::uninstall(&installation),
    };
    match program {
        Ok(line) => done.push(line),
        Err(error) => problems.push(error.message),
    }
    (done, problems)
}

/// Windows can't delete a running program, so it moves aside and goes once this keynook has
/// ended.
fn remove_program(binary: &Path) -> Result<(), KeynookError> {
    if cfg!(windows) {
        let aside = binary.with_extension("old");
        std::fs::rename(binary, &aside).map_err(|e| KeynookError::new(e.to_string()))?;
        return installers::remove_by_hand_after_exit(&aside);
    }
    std::fs::remove_file(binary).map_err(|e| KeynookError::new(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::asks_before_uninstall;

    #[test]
    fn uninstalling_without_a_terminal_asks_the_person_unless_a_preview() {
        assert!(
            asks_before_uninstall(false, false),
            "an agent's uninstall asks"
        );
        assert!(
            !asks_before_uninstall(true, false),
            "a person at a terminal said yes there"
        );
        assert!(
            !asks_before_uninstall(false, true),
            "a preview deletes only its own keys"
        );
    }
}
