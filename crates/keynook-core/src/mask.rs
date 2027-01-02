//! Masking: replaces key values in a program's output with their names as it streams by.

/// Values shorter than this aren't masked: replacing `true` or `8080` everywhere would
/// garble output, and values that short are rarely secrets.
pub const MINIMUM_LENGTH: usize = 8;

/// Rewrites a byte stream, replacing each value with `<NAME>`. Holds back only the bytes at
/// the end of a chunk that could be the start of a value, so prompts without a line break
/// still show at once.
pub struct Masker {
    /// Value, replacement; longest values first so one that contains another wins.
    secrets: Vec<(Vec<u8>, Vec<u8>)>,
    pending: Vec<u8>,
}

impl Masker {
    pub fn new<'a>(values: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut secrets: Vec<(Vec<u8>, Vec<u8>)> = values
            .into_iter()
            .filter(|(_, value)| value.len() >= MINIMUM_LENGTH)
            .map(|(name, value)| (value.as_bytes().to_vec(), format!("<{name}>").into_bytes()))
            .collect();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.0.len()));
        secrets.dedup_by(|a, b| a.0 == b.0);
        Self {
            secrets,
            pending: Vec::new(),
        }
    }

    /// The same values, with nothing held back: for a second stream.
    pub fn clone_empty(&self) -> Self {
        Self {
            secrets: self.secrets.clone(),
            pending: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.secrets.is_empty()
    }

    /// The output for `chunk`: everything that can't be part of a value yet.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.pending.extend_from_slice(chunk);
        let (out, keep) = self.scan(false);
        self.pending.drain(..self.pending.len() - keep);
        out
    }

    /// Whatever is still held back, at the end of the stream.
    pub fn finish(&mut self) -> Vec<u8> {
        let (out, _) = self.scan(true);
        self.pending.clear();
        out
    }

    /// Masks `pending`; returns the output and how many trailing bytes to keep.
    fn scan(&self, last: bool) -> (Vec<u8>, usize) {
        let data = &self.pending;
        let mut out = Vec::with_capacity(data.len());
        let mut index = 0;
        'outer: while index < data.len() {
            let rest = &data[index..];
            for (value, replacement) in &self.secrets {
                if rest.starts_with(value) {
                    out.extend_from_slice(replacement);
                    index += value.len();
                    continue 'outer;
                }
                // It may still turn out to be this value, which goes before any shorter one
                // it starts with.
                if !last && value.starts_with(rest) {
                    return (out, rest.len());
                }
            }
            out.push(data[index]);
            index += 1;
        }
        (out, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(masker: &mut Masker, chunks: &[&str]) -> String {
        let mut out = Vec::new();
        for chunk in chunks {
            out.extend(masker.push(chunk.as_bytes()));
        }
        out.extend(masker.finish());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn values_split_across_chunks_are_still_masked() {
        let mut masker = Masker::new([("API_KEY", "sk-abcdef123456")]);
        assert_eq!(
            run(&mut masker, &["key=sk-abc", "def12", "3456 done\n"]),
            "key=<API_KEY> done\n"
        );
    }

    #[test]
    fn text_that_only_looks_like_a_start_is_released() {
        let mut masker = Masker::new([("API_KEY", "sk-abcdef123456")]);
        assert_eq!(masker.push(b"Password: "), b"Password: ");
        assert_eq!(masker.push(b"sk-ab"), b"");
        assert_eq!(masker.push(b"X"), b"sk-abX");
        assert_eq!(masker.finish(), b"");
    }

    #[test]
    fn short_values_are_left_alone_and_longest_wins() {
        let mut masker = Masker::new([
            ("SHORT", "abc"),
            ("A", "secretvalue"),
            ("B", "secretvalue-longer"),
        ]);
        assert_eq!(
            run(&mut masker, &["abc secretvalue-longer secretvalue"]),
            "abc <B> <A>"
        );
    }

    #[test]
    fn the_longest_value_wins_when_it_arrives_in_pieces() {
        let values = [("A", "secretvalue"), ("B", "secretvalue-longer")];
        let mut masker = Masker::new(values);
        assert_eq!(run(&mut masker, &["secretvalue", "-longer\n"]), "<B>\n");
        assert_eq!(
            run(&mut masker, &["secretvalue", "-short\n"]),
            "<A>-short\n"
        );
        assert_eq!(run(&mut masker, &["secretvalue"]), "<A>");
    }

    #[test]
    fn a_cut_off_start_at_the_end_is_printed() {
        let mut masker = Masker::new([("A", "secretvalue")]);
        assert_eq!(run(&mut masker, &["ends with secret"]), "ends with secret");
    }
}
