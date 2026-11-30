use std::fmt;

/// The name of an environment variable Keynook manages, such as `GITHUB_TOKEN`.
///
/// A name uses uppercase letters, digits and underscores, doesn't start with a digit, and isn't
/// one of the variables the system and shells depend on.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyName(String);

/// Variables that the system, the dynamic loader or a shell sets or reads. Publishing one of
/// these to every app would break them, or let a stored value change how programs load.
const RESERVED_NAMES: &[&str] = &[
    "_",
    "DISPLAY",
    "EDITOR",
    "HOME",
    "IFS",
    "LANG",
    "LOGNAME",
    "OLDPWD",
    "PATH",
    "PS1",
    "PS2",
    "PS4",
    "PWD",
    "SHELL",
    "SHLVL",
    "SSH_AUTH_SOCK",
    "TERM",
    "TMPDIR",
    "USER",
    "VISUAL",
    "__CF_USER_TEXT_ENCODING",
];
const RESERVED_PREFIXES: &[&str] = &["DYLD_", "LD_", "LC_", "KEYNOOK_"];

impl KeyName {
    pub fn new(raw: &str) -> Result<Self, KeyNameError> {
        let Some(first) = raw.chars().next() else {
            return Err(KeyNameError::Empty);
        };
        if !raw.chars().all(is_allowed) {
            return Err(KeyNameError::InvalidCharacters {
                raw: raw.to_owned(),
                suggestion: suggestion(raw),
            });
        }
        if first.is_ascii_digit() {
            return Err(KeyNameError::StartsWithDigit(raw.to_owned()));
        }
        if is_reserved(raw) {
            return Err(KeyNameError::Reserved(raw.to_owned()));
        }
        Ok(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for KeyName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for KeyName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

pub(crate) fn is_reserved(raw: &str) -> bool {
    RESERVED_NAMES.contains(&raw)
        || RESERVED_PREFIXES
            .iter()
            .any(|prefix| raw.starts_with(prefix))
}

fn is_allowed(character: char) -> bool {
    character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
}

/// The valid name a person most likely meant: `gh-token` becomes `GH_TOKEN`.
fn suggestion(raw: &str) -> Option<String> {
    let mapped: String = raw
        .to_uppercase()
        .chars()
        .map(|character| {
            if is_allowed(character) {
                character
            } else {
                '_'
            }
        })
        .collect();
    KeyName::new(&mapped).ok().map(|name| name.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyNameError {
    Empty,
    InvalidCharacters {
        raw: String,
        suggestion: Option<String>,
    },
    StartsWithDigit(String),
    Reserved(String),
}

impl fmt::Display for KeyNameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("A key name can't be empty."),
            Self::InvalidCharacters { raw, suggestion } => {
                write!(
                    formatter,
                    "\"{raw}\" isn't a valid key name. Use uppercase letters, digits and underscores"
                )?;
                match suggestion {
                    Some(suggestion) => write!(formatter, ", like {suggestion}."),
                    None => formatter.write_str("."),
                }
            }
            Self::StartsWithDigit(raw) => write!(
                formatter,
                "{raw} starts with a digit, which an environment variable name can't. Try _{raw}."
            ),
            Self::Reserved(raw) => write!(
                formatter,
                "{raw} is reserved: the system or your shell relies on it, so Keynook won't manage it."
            ),
        }
    }
}

impl std::error::Error for KeyNameError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_environment_variable_names() {
        for raw in ["GH_TOKEN", "_1", "A", "API_KEY_21ST_DEV", "OPENAI_API_KEY"] {
            assert_eq!(KeyName::new(raw).unwrap().as_str(), raw);
        }
    }

    #[test]
    fn rejects_an_empty_name() {
        assert_eq!(KeyName::new(""), Err(KeyNameError::Empty));
    }

    #[test]
    fn suggests_the_name_that_was_meant() {
        assert_eq!(
            KeyName::new("gh-token"),
            Err(KeyNameError::InvalidCharacters {
                raw: "gh-token".into(),
                suggestion: Some("GH_TOKEN".into())
            })
        );
    }

    #[test]
    fn rejects_a_leading_digit() {
        assert_eq!(
            KeyName::new("21ST_KEY"),
            Err(KeyNameError::StartsWithDigit("21ST_KEY".into()))
        );
    }

    #[test]
    fn refuses_variables_the_system_relies_on() {
        for raw in [
            "PATH",
            "HOME",
            "DYLD_INSERT_LIBRARIES",
            "LD_PRELOAD",
            "LC_ALL",
            "KEYNOOK_SHELL",
        ] {
            assert_eq!(KeyName::new(raw), Err(KeyNameError::Reserved(raw.into())));
        }
    }

    #[test]
    fn rejects_non_ascii_letters() {
        assert!(KeyName::new("CLÉ").is_err());
    }
}
