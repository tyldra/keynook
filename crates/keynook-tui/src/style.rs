use std::ops::{BitOr, BitOrAssign};

use keynook_core::preferences::Accent;

use crate::palette::Palette;

/// Text attributes by role. The colours come from the terminal's own palette, so the screen
/// follows the person's theme instead of imposing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Style(pub u32);

impl Style {
    pub const NONE: Style = Style(0);
    /// Names and the thing in focus.
    pub const STRONG: Style = Style(1 << 0);
    /// Secondary text: headers, hints, explanations.
    pub const QUIET: Style = Style(1 << 1);
    /// The one accent: the selection, carets and the chosen option.
    pub const ACCENT: Style = Style(1 << 2);
    pub const GOOD: Style = Style(1 << 3);
    pub const WARN: Style = Style(1 << 4);
    pub const BAD: Style = Style(1 << 5);
    /// Underlined, so it reads as a match or a field without colour.
    pub const FIELD: Style = Style(1 << 6);
    /// The focused button: shown in reverse, which needs no colour either.
    pub const FOCUSED: Style = Style(1 << 7);
    /// The selected row: a soft surface, or a reverse bar when the terminal didn't say what
    /// its colours are.
    pub const SELECTED: Style = Style(1 << 8);
    /// Borders and rules: a hairline, quieter than any text.
    pub const LINE: Style = Style(1 << 9);
    /// What sits behind an open dialog.
    pub const FAINT: Style = Style(1 << 10);
    /// Under the pointer: a soft surface, or an underline where there's no room for one.
    pub const HOVERED: Style = Style(1 << 11);
    /// Drawn in one accent colour whatever the chosen one is, for the colour choices themselves.
    pub const SWATCH_TERMINAL: Style = Style(1 << 12);
    pub const SWATCH_BLUE: Style = Style(1 << 13);
    pub const SWATCH_VIOLET: Style = Style(1 << 14);
    pub const SWATCH_PINK: Style = Style(1 << 15);
    /// A dialog's surface: a step lighter than the screen.
    pub const RAISED: Style = Style(1 << 16);
    /// A text field: a flat tinted line, or underlined without colours.
    pub const INPUT: Style = Style(1 << 17);
    /// The screen behind a dialog: darker, with its text faded.
    pub const SCRIM: Style = Style(1 << 18);
    /// The shadow a dialog casts on the screen behind it.
    pub const SHADOW: Style = Style(1 << 19);
    /// A small tinted block, like a profile or a choice: tinted with the accent, warn or bad
    /// when it has one of them.
    pub const CHIP: Style = Style(1 << 20);
    /// The header while prod is on: tinted with the bad colour from end to end.
    pub const PROD_BAR: Style = Style(1 << 21);

    pub fn contains(self, other: Style) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn union(self, other: Style) -> Style {
        Style(self.0 | other.0)
    }

    pub fn intersection(self, other: Style) -> Style {
        Style(self.0 & other.0)
    }

    pub fn insert(&mut self, other: Style) {
        self.0 |= other.0;
    }

    pub fn swatch(accent: Accent) -> Style {
        match accent {
            Accent::Terminal => Self::SWATCH_TERMINAL,
            Accent::Blue => Self::SWATCH_BLUE,
            Accent::Violet => Self::SWATCH_VIOLET,
            Accent::Pink => Self::SWATCH_PINK,
        }
    }

    /// The SGR parameters for this style.
    pub fn codes(self, palette: &Palette) -> Vec<String> {
        let tones = palette.tones.as_ref();
        let mut codes: Vec<String> = Vec::new();
        // Under the pointer: a surface where it shows; on a bar or a button that already has
        // one, or without colours, an underline.
        if self.contains(Self::HOVERED)
            && (tones.is_none() || self.contains(Self::SELECTED) || self.contains(Self::FOCUSED))
        {
            codes.push("4".into());
        }
        if self.contains(Self::STRONG) {
            codes.push("1".into());
        }
        if self.contains(Self::QUIET) {
            codes.push(tones.map_or("2".into(), |t| t.quiet.clone()));
        }
        if self.contains(Self::LINE) {
            codes.push(tones.map_or("2".into(), |t| t.line.clone()));
        }
        if self.contains(Self::FAINT) {
            codes.push(tones.map_or("2".into(), |t| t.faint.clone()));
        }
        if self.contains(Self::FIELD) {
            codes.push("4".into());
        }
        if self.contains(Self::FOCUSED) {
            codes.push("7".into());
        }
        if self.contains(Self::SELECTED) && tones.is_none() {
            // The bar is the whole row in reverse, in the accent where there is colour.
            codes.push("7".into());
            if palette.colors {
                codes.push(palette.code(palette.accent));
            }
            return codes;
        }
        if let Some(tones) = tones {
            // One background, the most specific role winning.
            let mut background: Option<&String> = None;
            if self.contains(Self::RAISED) {
                background = Some(&tones.raised);
            }
            if self.contains(Self::PROD_BAR) {
                background = Some(&tones.danger_soft);
            }
            if self.contains(Self::SCRIM) {
                background = Some(&tones.scrim);
            }
            if self.contains(Self::INPUT) {
                background = Some(&tones.input);
            }
            if self.contains(Self::CHIP) {
                background = Some(if self.contains(Self::ACCENT) {
                    &tones.accent_soft
                } else if self.contains(Self::WARN) {
                    &tones.warn_soft
                } else if self.contains(Self::BAD) {
                    &tones.danger_soft
                } else {
                    &tones.input
                });
            }
            if self.contains(Self::SELECTED) {
                background = Some(&tones.surface);
            }
            if self.contains(Self::HOVERED)
                && !self.contains(Self::SELECTED)
                && !self.contains(Self::FOCUSED)
            {
                background = Some(&tones.hover);
            }
            if self.contains(Self::SHADOW) {
                background = Some(&tones.shadow);
            }
            if let Some(background) = background {
                codes.push(background.clone());
            }
        } else if self.contains(Self::INPUT) {
            codes.push("4".into());
        }
        if !palette.colors {
            return codes;
        }
        if self.contains(Self::ACCENT) {
            codes.push(palette.code(palette.accent));
        }
        for accent in Accent::ALL {
            if self.contains(Self::swatch(accent)) {
                codes.push(palette.code(accent));
            }
        }
        if self.contains(Self::GOOD) {
            codes.push("32".into());
        }
        if self.contains(Self::WARN) {
            codes.push("33".into());
        }
        if self.contains(Self::BAD) {
            codes.push("31".into());
        }
        codes
    }
}

impl BitOr for Style {
    type Output = Style;
    fn bitor(self, other: Style) -> Style {
        self.union(other)
    }
}

impl BitOrAssign for Style {
    fn bitor_assign(&mut self, other: Style) {
        self.insert(other);
    }
}

/// A run of text in one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

/// One screen row, built from styled spans. Widths count characters, which matches the
/// terminal for the text Keynook shows: key names are ASCII and the symbols are one cell wide.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    pub spans: Vec<Span>,
}

impl Line {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(text: impl Into<String>, style: Style) -> Self {
        let mut line = Self::new();
        line.add(text, style);
        line
    }

    pub fn plain_text(text: impl Into<String>) -> Self {
        Self::text(text, Style::NONE)
    }

    pub fn from_spans(spans: Vec<Span>) -> Self {
        Self { spans }
    }

    pub fn add(&mut self, text: impl Into<String>, style: Style) {
        let text = text.into();
        if !text.is_empty() {
            self.spans.push(Span { text, style });
        }
    }

    /// Pads with spaces to `column`.
    pub fn pad(&mut self, column: usize) {
        let width = self.width();
        if width < column {
            self.add(" ".repeat(column - width), Style::NONE);
        }
    }

    pub fn width(&self) -> usize {
        self.spans.iter().map(|s| s.text.chars().count()).sum()
    }

    /// The text without styles, for tests.
    pub fn plain(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// The line cut to `limit` cells, ending in "…" when something was cut.
    pub fn truncated(&self, limit: usize) -> Line {
        if self.width() <= limit {
            return self.clone();
        }
        if limit == 0 {
            return Line::new();
        }
        let mut result = Line::new();
        let mut room = limit - 1;
        for span in &self.spans {
            if room == 0 {
                break;
            }
            let piece: String = span.text.chars().take(room).collect();
            room -= piece.chars().count();
            result.add(piece, span.style);
        }
        let last = self.spans.last().map_or(Style::NONE, |s| s.style);
        result.add("…", last);
        result
    }

    /// This line with `style` added to every cell.
    pub fn styled(&self, style: Style) -> Line {
        if style.is_empty() {
            return self.clone();
        }
        Line::from_spans(
            self.spans
                .iter()
                .map(|s| Span {
                    text: s.text.clone(),
                    style: s.style | style,
                })
                .collect(),
        )
    }

    pub fn ansi(&self, palette: &Palette) -> String {
        self.spans
            .iter()
            .map(|span| {
                let codes = span.style.codes(palette);
                if codes.is_empty() {
                    span.text.clone()
                } else {
                    format!("\u{1B}[{}m{}\u{1B}[0m", codes.join(";"), span.text)
                }
            })
            .collect()
    }
}

/// Fits text into `width` cells, cutting it with "…".
pub fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    if width <= 1 {
        return text.chars().take(width).collect();
    }
    let mut cut: String = text.chars().take(width - 1).collect();
    cut.push('…');
    cut
}

/// Splits text into lines of at most `width` cells at spaces.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    if width <= 8 {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        if current.is_empty() {
            current = word.to_owned();
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current = word.to_owned();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// "Every new terminal" from "every new terminal".
pub fn capitalized_first(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}
