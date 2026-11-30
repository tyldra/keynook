use std::collections::{HashMap, HashSet};

use crate::dotenv::{Content, Line};
use crate::error::KeynookError;
use crate::error::Result;
use crate::vault::{Publication, Vault};
use crate::{KeyName, KeyScope, SecretValue};

/// A line that wasn't imported, and why. The reason never quotes a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub line: usize,
    pub name: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub name: KeyName,
    pub error: KeynookError,
}

/// What an import did. It reads the lines it is given and never changes the file they came from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub imported: Vec<KeyName>,
    pub already_in_keynook: Vec<KeyName>,
    /// Names asked for with `only` that no line sets.
    pub not_found: Vec<KeyName>,
    pub skipped: Vec<Skipped>,
    pub failed: Vec<Failure>,
}

impl Vault {
    /// Adds each assignment as a key with `scope`. When a name is set more than once, the last
    /// line wins, as in a shell. With `only`, other names and unreadable lines are ignored.
    /// A key that is already in Keynook keeps its value.
    pub fn import_lines(
        &self,
        lines: &[Line],
        only: Option<&[KeyName]>,
        scope: KeyScope,
        dry_run: bool,
    ) -> Result<ImportReport> {
        let mut report = ImportReport::default();
        let wanted: Option<HashSet<&str>> =
            only.map(|names| names.iter().map(KeyName::as_str).collect());
        let mut latest: HashMap<&str, (usize, &str)> = HashMap::new();
        let mut order: Vec<&str> = Vec::new();
        for line in lines {
            if let Some(wanted) = &wanted
                && !wanted.contains(line.name.as_deref().unwrap_or(""))
            {
                continue;
            }
            match &line.content {
                Content::Unreadable(reason) => report.skipped.push(Skipped {
                    line: line.number,
                    name: line.name.clone(),
                    reason: reason.clone(),
                }),
                Content::Value(value) => {
                    let Some(name) = line.name.as_deref() else {
                        continue;
                    };
                    if latest.insert(name, (line.number, value)).is_none() {
                        order.push(name);
                    }
                }
            }
        }
        report.not_found = only
            .unwrap_or(&[])
            .iter()
            .filter(|n| !latest.contains_key(n.as_str()))
            .cloned()
            .collect();
        let registered: HashSet<KeyName> = self.names()?.into_iter().collect();
        for raw in order {
            let (number, text) = latest[raw];
            let skip = |reason: String| Skipped {
                line: number,
                name: Some(raw.to_owned()),
                reason,
            };
            let name = match KeyName::new(raw) {
                Ok(name) => name,
                Err(error) => {
                    report.skipped.push(skip(error.to_string()));
                    continue;
                }
            };
            let value = match SecretValue::new(text) {
                Ok(value) => value,
                Err(error) => {
                    report.skipped.push(skip(error.to_string()));
                    continue;
                }
            };
            if registered.contains(&name) {
                report.already_in_keynook.push(name);
                continue;
            }
            if dry_run {
                report.imported.push(name);
                continue;
            }
            match self.add(&name, &value, scope) {
                Ok(Publication::Failed(error)) => {
                    report.failed.push(Failure {
                        name: name.clone(),
                        error,
                    });
                    report.imported.push(name);
                }
                Ok(_) => report.imported.push(name),
                Err(error) => report.failed.push(Failure { name, error }),
            }
        }
        report.skipped.sort_by_key(|s| s.line);
        Ok(report)
    }
}
