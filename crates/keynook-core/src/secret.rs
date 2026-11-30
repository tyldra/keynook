use std::fmt;

/// A key's value. It prints as `<secret>` everywhere, so it can't reach a log or an error
/// message by accident; code that needs the text calls `exposed` on purpose.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// Values above this size are almost certainly a paste mistake, and the session keeps
    /// every published value in memory for each app.
    pub const MAXIMUM_BYTES: usize = 16_384;

    pub fn new(value: impl Into<String>) -> Result<Self, SecretValueError> {
        let value = value.into();
        if value.is_empty() {
            return Err(SecretValueError::Empty);
        }
        if value.len() > Self::MAXIMUM_BYTES {
            return Err(SecretValueError::TooLong { bytes: value.len() });
        }
        if value.chars().any(char::is_control) {
            return Err(SecretValueError::ControlCharacter);
        }
        Ok(Self(value))
    }

    /// The value itself, for the few places it must leave the process.
    pub fn exposed(&self) -> &str {
        &self.0
    }

    /// What a person can see to recognise the value without revealing it.
    pub fn hint(&self) -> String {
        ValueHint::of(self).text()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<secret>")
    }
}

impl fmt::Display for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<secret>")
    }
}

/// What may be shown of a value: its length and, for a long value, its last four characters.
/// Lists and the screen hold this instead of the value, so they don't keep every key in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueHint {
    pub length: usize,
    /// The last four characters, only for values of 16 characters or more.
    pub ending: Option<String>,
}

impl ValueHint {
    pub fn of(value: &SecretValue) -> Self {
        let characters: Vec<char> = value.0.chars().collect();
        let length = characters.len();
        let ending = (length >= 16).then(|| characters[length - 4..].iter().collect());
        Self { length, ending }
    }

    /// "…1234, 25 characters", or "8 characters" for a short value.
    pub fn text(&self) -> String {
        let count = if self.length == 1 {
            "1 character".to_owned()
        } else {
            format!("{} characters", self.length)
        };
        match &self.ending {
            Some(ending) => format!("…{ending}, {count}"),
            None => count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretValueError {
    Empty,
    ControlCharacter,
    TooLong { bytes: usize },
}

impl fmt::Display for SecretValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("The value is empty."),
            Self::ControlCharacter => formatter.write_str(
                "The value has a line break or another control character, which an environment variable can't carry.",
            ),
            Self::TooLong { bytes } => write!(
                formatter,
                "The value is {bytes} bytes; Keynook stores up to {}.",
                SecretValue::MAXIMUM_BYTES
            ),
        }
    }
}

impl std::error::Error for SecretValueError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_prints_its_value() {
        let value = SecretValue::new("sk-very-secret-value-1234").unwrap();
        assert_eq!(format!("{value}"), "<secret>");
        assert_eq!(format!("{value:?}"), "<secret>");
        assert!(!format!("{:?}", vec![value]).contains("very-secret"));
    }

    #[test]
    fn hint_shows_the_end_only_for_long_values() {
        assert_eq!(
            SecretValue::new("sk-very-secret-value-1234")
                .unwrap()
                .hint(),
            "…1234, 25 characters"
        );
        assert_eq!(SecretValue::new("short").unwrap().hint(), "5 characters");
    }

    #[test]
    fn rejects_line_breaks_and_empty_values() {
        assert_eq!(
            SecretValue::new("a\nb"),
            Err(SecretValueError::ControlCharacter)
        );
        assert_eq!(SecretValue::new(""), Err(SecretValueError::Empty));
    }

    #[test]
    fn rejects_oversized_values() {
        let big = "x".repeat(SecretValue::MAXIMUM_BYTES + 1);
        assert_eq!(
            SecretValue::new(big.clone()),
            Err(SecretValueError::TooLong { bytes: big.len() })
        );
    }
}
