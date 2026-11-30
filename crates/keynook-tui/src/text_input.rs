use crate::key::Key;

/// The text of a one-line field and its caret, edited the way macOS text fields and shells
/// are: arrows and option-arrows move, control-A and control-E jump to the ends, control-U and
/// control-K clear before and after the caret, control-W and option-backspace delete a word.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextInput {
    characters: Vec<char>,
    /// Where the next character goes, from 0 to characters.len().
    caret: usize,
}

impl TextInput {
    pub fn new(text: &str) -> Self {
        let characters: Vec<char> = text.chars().collect();
        Self {
            caret: characters.len(),
            characters,
        }
    }

    pub fn text(&self) -> String {
        self.characters.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.characters.is_empty()
    }

    pub fn count(&self) -> usize {
        self.characters.len()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn insert(&mut self, text: &str) {
        let inserted: Vec<char> = text.chars().collect();
        let count = inserted.len();
        self.characters.splice(self.caret..self.caret, inserted);
        self.caret += count;
    }

    pub fn clear(&mut self) {
        self.characters.clear();
        self.caret = 0;
    }

    /// Applies a key that edits text or moves the caret. Returns false for any other key. With
    /// moves off, as in a hidden value, the caret stays at the end.
    pub fn apply(&mut self, key: &Key, allow_moves: bool) -> bool {
        let count = self.count();
        match key {
            Key::Left | Key::Control('b') => {
                if allow_moves {
                    self.caret = self.caret.saturating_sub(1);
                }
            }
            Key::Right | Key::Control('f') => {
                if allow_moves {
                    self.caret = (self.caret + 1).min(count);
                }
            }
            Key::Home | Key::Control('a') => {
                if allow_moves {
                    self.caret = 0;
                }
            }
            Key::End | Key::Control('e') => self.caret = count,
            Key::WordLeft => {
                if allow_moves {
                    self.caret = self.word_start(self.caret);
                }
            }
            Key::WordRight => {
                if allow_moves {
                    self.caret = self.word_end(self.caret);
                }
            }
            Key::Backspace => {
                if self.caret > 0 {
                    self.characters.remove(self.caret - 1);
                    self.caret -= 1;
                }
            }
            Key::Delete | Key::Control('d') => {
                if self.caret < count {
                    self.characters.remove(self.caret);
                }
            }
            Key::Control('u') => {
                self.characters.drain(0..self.caret);
                self.caret = 0;
            }
            Key::Control('k') => {
                self.characters.truncate(self.caret);
            }
            Key::Control('w') | Key::DeleteWord => {
                let start = self.word_start(self.caret);
                self.characters.drain(start..self.caret);
                self.caret = start;
            }
            _ => return false,
        }
        true
    }

    /// The part of the text that fits in `room` cells with the caret in view, and the caret's
    /// column within it.
    pub fn visible(&self, room: usize) -> (String, usize) {
        let count = self.count();
        if count < room || room <= 1 {
            return (self.text(), self.caret);
        }
        let start = (self.caret + 1).saturating_sub(room).min(count + 1 - room);
        let end = count.min(start + room);
        (
            self.characters[start..end].iter().collect(),
            self.caret - start,
        )
    }

    /// Letters and digits make words; underscores split them, so option-left walks
    /// OPENAI_API_KEY one part at a time.
    fn is_word(&self, index: usize) -> bool {
        self.characters[index].is_alphanumeric()
    }

    fn word_start(&self, position: usize) -> usize {
        let mut index = position;
        while index > 0 && !self.is_word(index - 1) {
            index -= 1;
        }
        while index > 0 && self.is_word(index - 1) {
            index -= 1;
        }
        index
    }

    fn word_end(&self, position: usize) -> usize {
        let mut index = position;
        while index < self.count() && !self.is_word(index) {
            index += 1;
        }
        while index < self.count() && self.is_word(index) {
            index += 1;
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_at_the_caret() {
        let mut input = TextInput::new("OPENAI_KEY");
        assert!(input.apply(&Key::WordLeft, true));
        input.insert("API_");
        assert_eq!(input.text(), "OPENAI_API_KEY");
        input.apply(&Key::Control('w'), true);
        assert_eq!(input.text(), "OPENAI_KEY");
        input.apply(&Key::Control('a'), true);
        input.apply(&Key::Control('k'), true);
        assert!(input.is_empty());
        assert!(!input.apply(&Key::Enter, true));
    }

    #[test]
    fn a_hidden_value_keeps_its_caret_at_the_end() {
        let mut input = TextInput::new("secret");
        input.apply(&Key::Left, false);
        input.insert("!");
        assert_eq!(input.text(), "secret!");
    }

    #[test]
    fn shows_the_part_around_the_caret() {
        let input = TextInput::new("ABCDEFGHIJ");
        assert_eq!(input.visible(5), ("GHIJ".into(), 4));
        assert_eq!(TextInput::new("AB").visible(5), ("AB".into(), 2));
    }
}
