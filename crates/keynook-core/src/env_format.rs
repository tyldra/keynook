use crate::quoting::shell_quoted;
use crate::{KeyName, SecretValue};

/// The ways `keynook env` writes keys out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvFormat {
    /// `export NAME='value'` lines for zsh, bash and other POSIX shells.
    Sh,
    /// `$env:NAME = 'value'` lines for PowerShell.
    PowerShell,
    /// `NAME='value'` lines for a .env file.
    Dotenv,
    /// One JSON object from name to value.
    Json,
}

impl EnvFormat {
    pub fn render(self, entries: &[(KeyName, SecretValue)]) -> String {
        match self {
            Self::Sh => entries
                .iter()
                .map(|(name, value)| format!("export {name}={}\n", shell_quoted(value.exposed())))
                .collect(),
            Self::PowerShell => entries
                .iter()
                .map(|(name, value)| {
                    format!("$env:{name} = '{}'\n", value.exposed().replace('\'', "''"))
                })
                .collect(),
            Self::Dotenv => entries
                .iter()
                .map(|(name, value)| format!("{name}={}\n", dotenv_quoted(value.exposed())))
                .collect(),
            Self::Json => {
                let mut map = serde_json::Map::new();
                for (name, value) in entries {
                    map.entry(name.as_str())
                        .or_insert_with(|| serde_json::Value::String(value.exposed().to_owned()));
                }
                let mut text = serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".into());
                text.push('\n');
                text
            }
        }
    }
}

/// Single quotes when the value has none, since dotenv readers keep single-quoted text
/// literal; otherwise double quotes, escaping backslashes, double quotes, dollar signs and
/// backticks, so a shell that sources the file (`set -a; . ./.env`) runs nothing in it.
pub fn dotenv_quoted(value: &str) -> String {
    if !value.contains('\'') {
        return format!("'{value}'");
    }
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dotenv::{self, Content};

    fn entry(name: &str, value: &str) -> (KeyName, SecretValue) {
        (
            KeyName::new(name).unwrap(),
            SecretValue::new(value).unwrap(),
        )
    }

    fn read_back(text: &str) -> Vec<(String, Content)> {
        dotenv::parse(text)
            .into_iter()
            .filter_map(|l| l.name.map(|n| (n, l.content)))
            .collect()
    }

    #[test]
    fn dotenv_reads_what_env_writes() {
        let tricky = "it's \"quoted\" $HOME \\back ✓";
        let text = EnvFormat::Dotenv.render(&[entry("TRICKY", tricky), entry("B", "b")]);
        assert_eq!(
            read_back(&text),
            vec![
                ("TRICKY".into(), Content::Value(tricky.into())),
                ("B".into(), Content::Value("b".into()))
            ]
        );
        let shell = EnvFormat::Sh.render(&[entry("TRICKY", tricky)]);
        assert_eq!(
            read_back(&shell),
            vec![("TRICKY".into(), Content::Value(tricky.into()))]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_sourced_dotenv_file_runs_nothing() {
        let value = "ab'`touch pwned`$(touch pwned)";
        let text = EnvFormat::Dotenv.render(&[entry("TRICKY", value)]);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join(".env"), text).unwrap();
        let output = std::process::Command::new("/bin/sh")
            .current_dir(directory.path())
            .args(["-c", "set -a; . ./.env; printf %s \"$TRICKY\""])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(output.stdout).unwrap(), value);
        assert!(!directory.path().join("pwned").exists());
    }

    #[test]
    fn powershell_doubles_single_quotes() {
        assert_eq!(
            EnvFormat::PowerShell.render(&[entry("A", "it's")]),
            "$env:A = 'it''s'\n"
        );
    }
}
