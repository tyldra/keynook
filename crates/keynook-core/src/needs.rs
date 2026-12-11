//! The names a project's programs read, learned from files the project already has.

use std::collections::BTreeMap;
use std::path::Path;

use crate::KeyName;
use crate::dotenv::{self, Content};
use crate::project::ProjectEntry;

/// Files that list names, most specific first. Example files list what a project reads; files
/// with values (`.env`) list it too, and their values belong in the store instead.
pub const NAME_FILES: [&str; 10] = [
    ".keynook",
    ".env.example",
    ".env.sample",
    ".env.template",
    ".env.dist",
    ".env",
    ".env.local",
    ".env.development",
    ".env.development.local",
    ".env.test",
];

/// Where a need comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Listed in this file in the project's top folder.
    File(&'static str),
    /// Added with `keynook need NAME`.
    Added,
    /// Stored in the project's current environment.
    Environment,
}

/// A name the project reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub name: KeyName,
    /// The key that fills it: the name itself unless a binding says otherwise.
    pub key: KeyName,
    pub source: Source,
}

impl Need {
    /// Whether its name reads like a secret rather than a setting such as `PORT`. Missing
    /// names that don't are not worth warning about.
    pub fn looks_secret(&self) -> bool {
        matches!(self.source, Source::Added | Source::Environment)
            || looks_secret(self.name.as_str())
    }
}

const SECRET_WORDS: [&str; 9] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASS",
    "PAT",
    "CREDENTIAL",
    "AUTH",
    "DSN",
];

/// `OPENAI_API_KEY`, `GH_TOKEN` and `DATABASE_PASSWORD` look secret; `PORT` doesn't.
pub fn looks_secret(name: &str) -> bool {
    name.split('_').any(|part| SECRET_WORDS.contains(&part))
        || (name.ends_with("_URL") && name.contains("DATABASE"))
}

/// A regular file's text. Anything else, such as the pipe `keynook env-file` serves, is
/// skipped: reading it would take a serving meant for the program, or wait forever.
pub fn read_file(path: &Path) -> Option<String> {
    if !std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return None;
    }
    // Lossy, as shell history can hold bytes that aren't UTF-8.
    std::fs::read(path)
        .ok()
        .map(|data| String::from_utf8_lossy(&data).into_owned())
}

/// The names `root`'s files list, each with the first file that lists it.
pub fn discover(root: &Path) -> BTreeMap<KeyName, &'static str> {
    let mut found = BTreeMap::new();
    for file in NAME_FILES {
        let Some(text) = read_file(&root.join(file)) else {
            continue;
        };
        let names = if file == ".keynook" {
            keynook_file_names(&text)
        } else {
            dotenv::parse(&text)
                .into_iter()
                .filter_map(|line| line.name)
                .filter_map(|name| KeyName::new(&name).ok())
                .collect()
        };
        for name in names {
            found.entry(name).or_insert(file);
        }
    }
    found
}

/// The names in a 0.x `.keynook` file: one per line, `NAME` or `NAME = KEY`, with
/// `[profile]` sections and `#` comments.
pub fn keynook_file_names(text: &str) -> Vec<KeyName> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty() && !line.starts_with('['))
        .filter_map(|line| KeyName::new(line.split('=').next().unwrap_or("").trim()).ok())
        .collect()
}

/// What `root` needs: the names its files list, plus those added, minus those removed.
pub fn needs(root: &Path, entry: &ProjectEntry) -> Vec<Need> {
    let mut list: Vec<Need> = discover(root)
        .into_iter()
        .filter(|(name, _)| !entry.removed.contains(name))
        .map(|(name, file)| Need {
            key: entry.key_for(&name),
            name,
            source: Source::File(file),
        })
        .collect();
    for name in &entry.added {
        if !list.iter().any(|need| &need.name == name) {
            list.push(Need {
                key: entry.key_for(name),
                name: name.clone(),
                source: Source::Added,
            });
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// Values written in plain text in the project's `.env`-style files: name, file, line.
pub fn plain_values(root: &Path) -> Vec<(KeyName, &'static str, usize)> {
    let mut found = Vec::new();
    for file in NAME_FILES.iter().filter(|f| !is_example(f)) {
        let Some(text) = read_file(&root.join(file)) else {
            continue;
        };
        for line in dotenv::parse(&text) {
            if let (Some(name), Content::Value(value)) = (line.name, line.content)
                && !value.is_empty()
                && looks_secret(&name)
                && let Ok(name) = KeyName::new(&name)
            {
                found.push((name, *file, line.number));
            }
        }
    }
    found
}

/// Example files list names, and any value in them is a placeholder.
pub fn is_example(file: &str) -> bool {
    matches!(
        file,
        ".keynook" | ".env.example" | ".env.sample" | ".env.template" | ".env.dist"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_pipe_at_env_is_skipped_rather_than_read() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env.example"), "OPENAI_API_KEY=\n").unwrap();
        let status = std::process::Command::new("mkfifo")
            .arg(root.path().join(".env"))
            .status()
            .unwrap();
        assert!(status.success());
        // Would wait for a writer forever if it opened the pipe.
        let names = discover(root.path());
        assert_eq!(
            names.keys().map(KeyName::as_str).collect::<Vec<_>>(),
            vec!["OPENAI_API_KEY"]
        );
    }

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    #[test]
    fn names_come_from_the_files_a_project_already_has() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join(".env.example"),
            "OPENAI_API_KEY=\nPORT=3000\n",
        )
        .unwrap();
        std::fs::write(
            folder.path().join(".env"),
            "OPENAI_API_KEY=sk-real\nSTRIPE_SECRET=x\n",
        )
        .unwrap();
        std::fs::write(
            folder.path().join(".keynook"),
            "GH_TOKEN\n[prod]\nDB_URL = NEON_URL\n",
        )
        .unwrap();
        let found = discover(folder.path());
        assert_eq!(found[&name("OPENAI_API_KEY")], ".env.example");
        assert_eq!(found[&name("STRIPE_SECRET")], ".env");
        assert_eq!(found[&name("GH_TOKEN")], ".keynook");
        assert_eq!(found[&name("DB_URL")], ".keynook");
        assert_eq!(found.len(), 5);
    }

    #[test]
    fn added_removed_and_bound_names_change_what_is_needed() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(".env.example"), "A_KEY=\nB_KEY=\n").unwrap();
        let mut entry = ProjectEntry::default();
        entry.removed.insert(name("B_KEY"));
        entry.added.insert(name("C_TOKEN"));
        entry.bindings.insert(name("A_KEY"), name("A_KEY_WORK"));
        let list = needs(folder.path(), &entry);
        assert_eq!(
            list.iter()
                .map(|n| (n.name.as_str(), n.key.as_str()))
                .collect::<Vec<_>>(),
            vec![("A_KEY", "A_KEY_WORK"), ("C_TOKEN", "C_TOKEN")]
        );
    }

    #[test]
    fn only_real_values_in_secret_looking_names_count_as_plain_text() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(".env.example"), "A_KEY=placeholder\n").unwrap();
        std::fs::write(
            folder.path().join(".env"),
            "A_KEY=real\nPORT=3000\nB_TOKEN=\n",
        )
        .unwrap();
        assert_eq!(
            plain_values(folder.path()),
            vec![(name("A_KEY"), ".env", 1)]
        );
    }

    #[test]
    fn secret_looking_names() {
        for raw in [
            "OPENAI_API_KEY",
            "GH_TOKEN",
            "DB_PASSWORD",
            "SENTRY_DSN",
            "DATABASE_URL",
        ] {
            assert!(looks_secret(raw), "{raw}");
        }
        for raw in ["PORT", "NODE_ENV", "KEYBOARD", "API_URL"] {
            assert!(!looks_secret(raw), "{raw}");
        }
    }
}
