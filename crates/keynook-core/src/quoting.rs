/// Quotes `word` for POSIX shells: single quotes keep everything literal, and each `'`
/// inside becomes `'\''`.
pub fn shell_quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn single_quotes_survive() {
        assert_eq!(super::shell_quoted("it's"), "'it'\\''s'");
    }
}
