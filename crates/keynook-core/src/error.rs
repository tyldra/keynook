use std::fmt;

/// A failure Keynook explains to the person running it: what went wrong and, when there is
/// one, the step that fixes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeynookError {
    pub message: String,
    pub hint: Option<String>,
}

impl KeynookError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: Some(hint.into()),
        }
    }
}

impl fmt::Display for KeynookError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.hint {
            Some(hint) => write!(formatter, "{}\n{}", self.message, hint),
            None => formatter.write_str(&self.message),
        }
    }
}

impl std::error::Error for KeynookError {}

pub type Result<T, E = KeynookError> = std::result::Result<T, E>;
