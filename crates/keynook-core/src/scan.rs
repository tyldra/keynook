//! Finds keys written out in plain text, and moves them into the secret store.
//!
//! Looks in the project's `.env` files, the shell's startup files and its history. Findings
//! name files, lines and keys, never values.

use std::path::{Path, PathBuf};

use crate::dotenv::{self, Content};
use crate::error::{KeynookError, Result};
use crate::needs::{self, NAME_FILES};
use crate::project::EnvName;
use crate::{KeyName, SecretValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A `.env`-style file in a project.
    Project,
    /// A shell startup file, read by every shell and often kept in a dotfiles repository.
    Startup,
    /// Shell history.
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub file: PathBuf,
    pub line: usize,
    pub name: KeyName,
    pub place: Place,
    /// The project environment a file like .env.qa or .env.production holds values for.
    pub environment: Option<EnvName>,
}

/// The startup and history files of zsh and bash under `home` (zsh's under `ZDOTDIR`).
pub fn shell_files(home: &Path, zdotdir: Option<&str>) -> Vec<(PathBuf, Place)> {
    let zsh = zdotdir
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.to_owned());
    let mut files: Vec<(PathBuf, Place)> = [".zshenv", ".zprofile", ".zshrc", ".zlogin"]
        .iter()
        .map(|f| (zsh.join(f), Place::Startup))
        .collect();
    files.extend(
        [".bash_profile", ".bashrc", ".profile"]
            .iter()
            .map(|f| (home.join(f), Place::Startup)),
    );
    files.push((zsh.join(".zsh_history"), Place::History));
    files.push((home.join(".bash_history"), Place::History));
    files
}

/// Plain-text keys in `files` and in `project`'s `.env` files.
pub fn scan(project: Option<&Path>, files: &[(PathBuf, Place)]) -> Vec<Finding> {
    let mut findings = Vec::new();
    if let Some(root) = project {
        let environments = environment_files(root);
        for (name, file, line) in needs::plain_values(root) {
            if environments.iter().any(|(f, _)| f == file) {
                continue;
            }
            findings.push(Finding {
                file: root.join(file),
                line,
                name,
                place: Place::Project,
                environment: None,
            });
        }
        for (file, environment) in &environments {
            let path = root.join(file);
            let Some(text) = needs::read_file(&path) else {
                continue;
            };
            for (line, name, _) in assignments(&text, Place::Project) {
                findings.push(Finding {
                    file: path.clone(),
                    line,
                    name,
                    place: Place::Project,
                    environment: Some(environment.clone()),
                });
            }
        }
    }
    for (file, place) in files {
        let Some(text) = needs::read_file(file) else {
            continue;
        };
        for (line, name, _) in assignments(&text, *place) {
            findings.push(Finding {
                file: file.clone(),
                line,
                name,
                place: *place,
                environment: None,
            });
        }
    }
    findings
}

/// The files in a project's top folder that hold one environment's values, such as .env.qa
/// or .env.production, each with its environment. Examples and .local files aren't
/// environments.
pub fn environment_files(root: &Path) -> Vec<(String, EnvName)> {
    const NOT_ENVIRONMENTS: [&str; 7] = [
        "example", "sample", "template", "dist", "local", "defaults", "keys",
    ];
    let Ok(folder) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut files: Vec<(String, EnvName)> = folder
        .filter_map(|item| item.ok()?.file_name().into_string().ok())
        .filter_map(|file| {
            let suffix = file.strip_prefix(".env.")?;
            if suffix.contains('.') || NOT_ENVIRONMENTS.contains(&suffix) {
                return None;
            }
            let environment = EnvName::new(suffix).ok()?;
            Some((file, environment))
        })
        .collect();
    files.sort();
    files
}

/// Secret-looking literal assignments in a file: line number, name, value.
fn assignments(text: &str, place: Place) -> Vec<(usize, KeyName, String)> {
    match place {
        Place::Project | Place::Startup => dotenv::parse(text)
            .into_iter()
            .filter_map(|line| match (line.name, line.content) {
                (Some(name), Content::Value(value))
                    if !value.is_empty() && needs::looks_secret(&name) =>
                {
                    Some((line.number, KeyName::new(&name).ok()?, value))
                }
                _ => None,
            })
            .collect(),
        Place::History => text
            .split('\n')
            .enumerate()
            .flat_map(|(index, line)| {
                history_assignments(line)
                    .into_iter()
                    .map(move |(name, value)| (index + 1, name, value))
            })
            .collect(),
    }
}

/// `NAME=value` words in one history line, zsh's `: 1700000000:0;` prefix allowed.
fn history_assignments(line: &str) -> Vec<(KeyName, String)> {
    let command = match line.strip_prefix(": ") {
        Some(rest) => rest.split_once(';').map_or(rest, |(_, command)| command),
        None => line,
    };
    let mut found = Vec::new();
    for word in command.split_whitespace() {
        let Some((name, value)) = word.split_once('=') else {
            continue;
        };
        let value = value.trim_matches(|c| c == '"' || c == '\'');
        if value.is_empty()
            || value.contains('$')
            || value.contains('`')
            || !needs::looks_secret(name)
        {
            continue;
        }
        if let Ok(name) = KeyName::new(name) {
            found.push((name, value.to_owned()));
        }
    }
    found
}

/// The value a finding points at, read again from its file.
pub fn value_of(finding: &Finding) -> Result<SecretValue> {
    let text = std::fs::read(&finding.file).map_err(|error| {
        KeynookError::new(format!("Couldn't read {}: {error}", finding.file.display()))
    })?;
    let text = String::from_utf8_lossy(&text);
    let value = assignments(&text, finding.place)
        .into_iter()
        .find(|(line, name, _)| *line == finding.line && name == &finding.name)
        .map(|(_, _, value)| value)
        .ok_or_else(|| {
            KeynookError::new(format!(
                "{} changed: line {} no longer sets {}.",
                finding.file.display(),
                finding.line,
                finding.name
            ))
        })?;
    SecretValue::new(value).map_err(|error| {
        KeynookError::new(format!(
            "{} on line {}: {error}",
            finding.name, finding.line
        ))
    })
}

/// Deletes the lines `numbers` (1-based) from `file`, keeping everything else byte for byte.
pub fn remove_lines(file: &Path, numbers: &[usize]) -> Result<()> {
    let data = std::fs::read(file)
        .map_err(|error| KeynookError::new(format!("Couldn't read {}: {error}", file.display())))?;
    let kept: Vec<&[u8]> = data
        .split(|b| *b == b'\n')
        .enumerate()
        .filter(|(index, _)| !numbers.contains(&(index + 1)))
        .map(|(_, line)| line)
        .collect();
    let joined = kept.join(&b'\n');
    // Write in place, so the file keeps its owner, mode and links.
    std::fs::write(file, joined)
        .map_err(|error| KeynookError::new(format!("Couldn't write {}: {error}", file.display())))
}

/// Whether a file is one of the example files whose values are placeholders.
pub fn is_example(file: &Path) -> bool {
    file.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| NAME_FILES.contains(&n) && needs::is_example(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_keys_in_startup_files_history_and_the_project() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        std::fs::write(
            home.path().join(".zshrc"),
            "export PATH=$HOME/bin\nexport GH_TOKEN=ghp_plainvalue\nexport A_KEY=\"$(keynook get A_KEY)\"\n",
        )
        .unwrap();
        std::fs::write(
            home.path().join(".zsh_history"),
            ": 1700000000:0;OPENAI_API_KEY=sk-123456789 npm start\n: 1700000001:0;ls\n",
        )
        .unwrap();
        std::fs::write(
            project.path().join(".env"),
            "STRIPE_SECRET=sk_live_x\nPORT=1\n",
        )
        .unwrap();
        let files = shell_files(home.path(), None);
        let findings = scan(Some(project.path()), &files);
        let summary: Vec<(&str, usize, Place)> = findings
            .iter()
            .map(|f| (f.name.as_str(), f.line, f.place))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("STRIPE_SECRET", 1, Place::Project),
                ("GH_TOKEN", 2, Place::Startup),
                ("OPENAI_API_KEY", 1, Place::History),
            ]
        );
        assert_eq!(value_of(&findings[2]).unwrap().exposed(), "sk-123456789");
    }

    #[test]
    fn each_environment_file_fills_its_own_environment() {
        let project = tempfile::tempdir().unwrap();
        let write =
            |file: &str, text: &str| std::fs::write(project.path().join(file), text).unwrap();
        write(".env", "OPENAI_API_KEY=sk-shared-123\n");
        write(".env.development", "DATABASE_URL=postgres://dev\n");
        write(".env.qa", "DATABASE_URL=postgres://qa\n");
        write(".env.production", "DATABASE_URL=postgres://prod\n");
        write(".env.example", "DATABASE_URL=\n");
        write(".env.production.local", "DATABASE_URL=postgres://mine\n");
        let findings = scan(Some(project.path()), &[]);
        let summary: Vec<(&str, Option<&str>)> = findings
            .iter()
            .map(|f| (f.name.as_str(), f.environment.as_ref().map(EnvName::as_str)))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("OPENAI_API_KEY", None),
                ("DATABASE_URL", Some("dev")),
                ("DATABASE_URL", Some("prod")),
                ("DATABASE_URL", Some("qa")),
            ]
        );
    }

    #[test]
    fn removing_a_line_keeps_the_rest_exactly() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".env");
        std::fs::write(&file, "A=1\r\nB_KEY=secret\r\nC=3\n").unwrap();
        remove_lines(&file, &[2]).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "A=1\r\nC=3\n");
    }
}
