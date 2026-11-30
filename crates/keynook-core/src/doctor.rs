use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::KeyName;
use crate::paths::KeynookEnvironment;
use crate::plain_text_scan::PlainTextScan;
use crate::platform::{AgentStatus, LoginItem};
use crate::registry::Contents;
use crate::vault::{KeyStatus, SessionState, Stored, Vault};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Warning,
    Failure,
}

/// One finding from `keynook doctor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub title: String,
    pub level: Level,
    pub summary: String,
    pub fix: Option<String>,
}

impl DoctorCheck {
    pub fn new(title: &str, level: Level, summary: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            level,
            summary: summary.into(),
            fix: None,
        }
    }

    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

/// Checks each place a key passes through, from the registry to the shell, and names the
/// command that fixes what it finds. It never reads out a value.
pub struct Doctor<'a> {
    pub vault: &'a Vault,
    pub login_item: &'a dyn LoginItem,
    pub environment: &'a KeynookEnvironment,
    /// The path this `keynook` runs from.
    pub executable: String,
    /// `KEYNOOK_SHELL` from the shell that ran `doctor`, set by the shell integration.
    pub shell: Option<String>,
    pub plain_text: PlainTextScan,
    /// What the secret store is called here.
    pub store_name: &'a str,
    /// Why apps get no keys on this system, when they don't.
    pub no_apps_reason: Option<&'a str>,
}

impl Doctor<'_> {
    pub fn run(&self) -> Vec<DoctorCheck> {
        let contents = match self.vault.registry.load() {
            Ok(contents) => contents,
            Err(error) => return vec![DoctorCheck::new("Registry", Level::Failure, error.message)],
        };
        let statuses = self.vault.status_of(&contents.entries);
        vec![
            self.registry(&contents),
            self.store(&statuses),
            self.session(&statuses),
            self.login_agent(),
            self.shell_integration(),
            self.installation(),
            self.plain_text_copies(&contents.names().into_iter().collect()),
        ]
    }

    fn registry(&self, contents: &Contents) -> DoctorCheck {
        let place = self.environment.display(&self.vault.registry.file);
        if !contents.problems.is_empty() {
            let lines: Vec<String> = contents
                .problems
                .iter()
                .map(|p| format!("line {}: {}", p.line, p.reason))
                .collect();
            return DoctorCheck::new(
                "Registry",
                Level::Failure,
                format!("{place} has lines Keynook can't read: {}", lines.join("; ")),
            )
            .fix(format!("Edit {place} and fix or delete those lines."));
        }
        if contents.entries.is_empty() {
            return DoctorCheck::new(
                "Registry",
                Level::Warning,
                format!("No keys in {place} yet."),
            )
            .fix("keynook add NAME");
        }
        DoctorCheck::new(
            "Registry",
            Level::Ok,
            format!("{} in {place}", count(contents.entries.len())),
        )
    }

    fn store(&self, statuses: &[KeyStatus]) -> DoctorCheck {
        let title = self.store_name;
        let missing: Vec<&KeyName> = statuses
            .iter()
            .filter(|s| s.stored == Stored::Missing)
            .map(|s| &s.name)
            .collect();
        let unreadable: Vec<(&KeyName, &crate::KeynookError)> = statuses
            .iter()
            .filter_map(|s| match &s.stored {
                Stored::Failed(error) => Some((&s.name, error)),
                _ => None,
            })
            .collect();
        if let Some((name, error)) = unreadable.first() {
            let names: Vec<&KeyName> = unreadable.iter().map(|(n, _)| *n).collect();
            return DoctorCheck::new(
                title,
                Level::Failure,
                format!("Couldn't read {}: {}", join(&names), error.message),
            )
            .fix(
                error
                    .hint
                    .clone()
                    .unwrap_or_else(|| format!("keynook get {name} --reveal")),
            );
        }
        if let Some(first) = missing.first() {
            return DoctorCheck::new(
                title,
                Level::Failure,
                format!("No value stored for {}.", join(&missing)),
            )
            .fix(format!("keynook set {first}"));
        }
        let registered: HashSet<&str> = statuses.iter().map(|s| s.name.as_str()).collect();
        let mut untracked = match self.vault.store.stored_names() {
            Ok(names) => names
                .into_iter()
                .filter(|n| !registered.contains(n.as_str()))
                .collect::<Vec<_>>(),
            Err(error) => {
                return DoctorCheck::new(
                    title,
                    Level::Warning,
                    format!("Couldn't list the {title}'s items: {}", error.message),
                );
            }
        };
        untracked.sort();
        if let Some(first) = untracked.first() {
            return DoctorCheck::new(
                title,
                Level::Warning,
                format!(
                    "{title} items with no entry in the registry: {}.",
                    untracked.join(", ")
                ),
            )
            .fix(format!(
                "Add one back with keynook add {first}, or delete it in {title}."
            ));
        }
        DoctorCheck::new(title, Level::Ok, "Every key has a value.")
    }

    fn session(&self, statuses: &[KeyStatus]) -> DoctorCheck {
        if let Some(reason) = self.no_apps_reason {
            return DoctorCheck::new("Apps", Level::Ok, reason);
        }
        let (mut stale, mut absent, mut lingering) = (Vec::new(), Vec::new(), Vec::new());
        for status in statuses.iter().filter(|s| s.needs_publish()) {
            if let SessionState::Unknown(error) = &status.session {
                return DoctorCheck::new(
                    "Apps",
                    Level::Warning,
                    format!("Couldn't read the login session: {}", error.message),
                );
            }
            if !status.scope.reaches_apps() {
                lingering.push(&status.name);
            } else if status.session == SessionState::Absent {
                absent.push(&status.name);
            } else {
                stale.push(&status.name);
            }
        }
        if !lingering.is_empty() {
            return DoctorCheck::new(
                "Apps",
                Level::Warning,
                format!(
                    "Apps opened now still get {}, which their scope keeps out of apps.",
                    join(&lingering)
                ),
            )
            .fix("keynook publish");
        }
        if !stale.is_empty() || !absent.is_empty() {
            let mut parts = Vec::new();
            if !stale.is_empty() {
                parts.push(format!("out of date: {}", join(&stale)));
            }
            if !absent.is_empty() {
                parts.push(format!("not published: {}", join(&absent)));
            }
            return DoctorCheck::new(
                "Apps",
                Level::Warning,
                format!("Apps opened now would miss keys ({}).", parts.join("; ")),
            )
            .fix("keynook publish");
        }
        let for_apps = statuses.iter().filter(|s| s.scope.reaches_apps()).count();
        if for_apps == statuses.len() {
            return DoctorCheck::new("Apps", Level::Ok, "Apps opened now get every key.");
        }
        DoctorCheck::new(
            "Apps",
            Level::Ok,
            format!(
                "Apps opened now get {}; scope keeps {} out of apps.",
                count(for_apps),
                count(statuses.len() - for_apps)
            ),
        )
    }

    fn login_agent(&self) -> DoctorCheck {
        match self.login_item.status() {
            AgentStatus::NotInstalled => {
                let summary = if self.no_apps_reason.is_some() {
                    "Not installed, so new versions don't install by themselves at logon."
                } else {
                    "Not installed, so apps won't get keys after you log in again."
                };
                DoctorCheck::new("Login item", Level::Warning, summary).fix("keynook agent install")
            }
            AgentStatus::Installed { program, loaded } => {
                let Some(program) = program.filter(|p| Path::new(p).exists()) else {
                    return DoctorCheck::new(
                        "Login item",
                        Level::Failure,
                        "It runs a keynook that no longer exists.",
                    )
                    .fix("keynook agent install");
                };
                if !same_program(&program, &self.executable) {
                    return DoctorCheck::new(
                        "Login item",
                        Level::Warning,
                        format!("It runs {program}, not this keynook ({}).", self.executable),
                    )
                    .fix(format!("{} agent install", self.executable));
                }
                if !loaded {
                    return DoctorCheck::new(
                        "Login item",
                        Level::Warning,
                        "Installed but not loaded.",
                    )
                    .fix("keynook agent install");
                }
                DoctorCheck::new(
                    "Login item",
                    Level::Ok,
                    "Runs keynook publish at each login.",
                )
            }
        }
    }

    fn shell_integration(&self) -> DoctorCheck {
        match &self.shell {
            Some(shell) => {
                DoctorCheck::new("Shell", Level::Ok, format!("Loaded in this {shell} shell."))
            }
            None => DoctorCheck::new(
                "Shell",
                Level::Warning,
                "This shell didn't load Keynook, so it may hold old values.",
            )
            .fix("keynook setup, then open a new terminal."),
        }
    }

    fn installation(&self) -> DoctorCheck {
        let build = [
            "/target/debug/",
            "/target/release/",
            "\\target\\debug\\",
            "\\target\\release\\",
            "/.build/",
        ];
        if build.iter().any(|folder| self.executable.contains(folder)) {
            return DoctorCheck::new(
                "Install",
                Level::Warning,
                format!(
                    "This keynook is a build output ({}); rebuilding replaces it.",
                    self.executable
                ),
            )
            .fix("Install it with ./scripts/install.sh and use that copy.");
        }
        DoctorCheck::new(
            "Install",
            Level::Ok,
            self.environment.display(Path::new(&self.executable)),
        )
    }

    fn plain_text_copies(&self, registered: &HashSet<KeyName>) -> DoctorCheck {
        let findings = self.plain_text.findings(registered);
        if findings.is_empty() {
            return DoctorCheck::new(
                "Plain text",
                Level::Ok,
                "No keys written out in your shell startup files.",
            );
        }
        let places: Vec<String> = findings
            .iter()
            .map(|f| {
                format!(
                    "{} line {} ({})",
                    self.environment.display(&f.file),
                    f.line,
                    f.name
                )
            })
            .collect();
        let mut by_file: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for finding in findings.iter().filter(|f| !f.in_keynook) {
            let index = self
                .plain_text
                .files
                .iter()
                .position(|f| f == &finding.file)
                .unwrap_or(usize::MAX);
            by_file.entry(index).or_default().push(&finding.name);
        }
        let fixes: Vec<String> = by_file
            .iter()
            .filter_map(|(index, names)| {
                let file = self.plain_text.files.get(*index)?;
                let only: Vec<String> = names.iter().map(|n| format!("--only {n}")).collect();
                Some(format!(
                    "keynook import {} {}",
                    self.environment.display(file),
                    only.join(" ")
                ))
            })
            .collect();
        let fix = if fixes.is_empty() {
            "Delete those lines: Keynook already gives these keys to your shells.".to_owned()
        } else {
            format!(
                "Move them into Keynook with {}, then delete the lines.",
                fixes.join("; ")
            )
        };
        DoctorCheck::new(
            "Plain text",
            Level::Warning,
            format!("Keys written out in plain text: {}.", places.join(", ")),
        )
        .fix(fix)
    }
}

fn same_program(a: &str, b: &str) -> bool {
    a == b
        || std::fs::canonicalize(a)
            .ok()
            .zip(std::fs::canonicalize(b).ok())
            .is_some_and(|(x, y)| x == y)
}

fn count(number: usize) -> String {
    if number == 1 {
        "1 key".into()
    } else {
        format!("{number} keys")
    }
}

fn join(names: &[&KeyName]) -> String {
    names
        .iter()
        .map(|n| n.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
