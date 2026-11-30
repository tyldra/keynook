use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::KeyName;
use crate::dotenv::{self, Content};

/// A line that sets a key to a literal value in a startup file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub file: PathBuf,
    pub line: usize,
    pub name: String,
    /// Whether Keynook already holds this key, so the line is only a stale copy.
    pub in_keynook: bool,
}

/// Name endings that usually mean a secret.
const SECRET_SUFFIXES: [&str; 5] = ["_KEY", "_TOKEN", "_SECRET", "_PASSWORD", "_PAT"];

/// Finds keys written out in plain text in shell startup files, where every program that
/// reads the file, every backup and every dotfiles repository gets a copy.
#[derive(Debug, Clone)]
pub struct PlainTextScan {
    pub files: Vec<PathBuf>,
}

impl PlainTextScan {
    /// The startup files of zsh and bash under `home`, using `ZDOTDIR` for zsh when it is set.
    pub fn startup_files(home: &Path, zdotdir: Option<&str>) -> Vec<PathBuf> {
        let zsh = zdotdir
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.to_owned());
        [".zshenv", ".zprofile", ".zshrc", ".zlogin"]
            .iter()
            .map(|f| zsh.join(f))
            .chain(
                [".bash_profile", ".bashrc", ".profile"]
                    .iter()
                    .map(|f| home.join(f)),
            )
            .collect()
    }

    /// Lines that set a registered key, or a variable whose name looks like a secret, to a
    /// literal value. Lines that take the value from a command hold no secret.
    pub fn findings(&self, registered: &HashSet<KeyName>) -> Vec<Finding> {
        let mut findings = Vec::new();
        for file in &self.files {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            for line in dotenv::parse(&text) {
                let (Some(name), Content::Value(_)) = (line.name, line.content) else {
                    continue;
                };
                let in_keynook = KeyName::new(&name).is_ok_and(|key| registered.contains(&key));
                if in_keynook || looks_secret(&name) {
                    findings.push(Finding {
                        file: file.clone(),
                        line: line.number,
                        name,
                        in_keynook,
                    });
                }
            }
        }
        findings
    }
}

fn looks_secret(name: &str) -> bool {
    let upper = name.to_uppercase();
    SECRET_SUFFIXES.iter().any(|suffix| upper.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_literal_keys_but_not_commands() {
        let directory = tempfile::tempdir().unwrap();
        let rc = directory.path().join(".zshrc");
        std::fs::write(
            &rc,
            "export PATH=\"$HOME/bin:$PATH\"\nexport GH_TOKEN=ghp_plain\nexport OPENAI_API_KEY=\"$(keynook get OPENAI_API_KEY)\"\nexport STRIPE_SECRET='sk_live_x'\nexport EDITOR=vim\n",
        )
        .unwrap();
        let scan = PlainTextScan {
            files: vec![rc, directory.path().join(".missing")],
        };
        let registered: HashSet<KeyName> = ["GH_TOKEN", "OPENAI_API_KEY"]
            .iter()
            .map(|n| KeyName::new(n).unwrap())
            .collect();
        let findings = scan.findings(&registered);
        assert_eq!(
            findings.iter().map(|f| f.line).collect::<Vec<_>>(),
            vec![2, 4]
        );
        assert_eq!(
            findings.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            vec!["GH_TOKEN", "STRIPE_SECRET"]
        );
        assert_eq!(
            findings.iter().map(|f| f.in_keynook).collect::<Vec<_>>(),
            vec![true, false]
        );
    }

    #[test]
    fn zsh_files_follow_zdotdir() {
        let files = PlainTextScan::startup_files(Path::new("/Users/me"), Some("/Users/me/.zsh"));
        assert!(files.contains(&PathBuf::from("/Users/me/.zsh/.zshrc")));
        assert!(files.contains(&PathBuf::from("/Users/me/.bashrc")));
        assert!(!files.contains(&PathBuf::from("/Users/me/.zshrc")));
    }
}
