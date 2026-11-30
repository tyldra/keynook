use std::collections::BTreeSet;
use std::ops::Range;

use crate::key::Key;
use crate::style::{Line, Span, Style};

/// What a click on part of the screen means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    /// The same as pressing the key, as for the hints at the bottom and dialog buttons.
    Key(Key),
    /// A key in the list, by its place among the keys shown.
    Row(usize),
    /// The search box.
    Search,
    /// A part of a dialog: a field, or an option, by number.
    Part(usize),
    Option(usize),
    /// Inside a dialog, on nothing that acts.
    Inside,
    /// Empty space; behind an open dialog, a click here closes it.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub row: usize,
    pub column: usize,
    /// Shown in a text field. Elsewhere it's hidden but parked on the selection, so screen
    /// magnifiers that follow the cursor follow the selection.
    pub is_visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub row: isize,
    pub columns: Range<usize>,
    pub click: Click,
}

/// The mouse pointer's shape over what's under it, for terminals that can change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointer {
    #[default]
    Default,
    Pointer,
    Text,
}

impl Pointer {
    pub fn raw(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Pointer => "pointer",
            Self::Text => "text",
        }
    }
}

/// One drawn screen: its lines, where the terminal's cursor goes, and what each part does when
/// clicked.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub lines: Vec<Line>,
    pub caret: Option<Caret>,
    pub pointer: Pointer,
    pub targets: Vec<Target>,
}

impl Frame {
    /// What a click at a cell, counted from 0, means.
    pub fn click(&self, row: usize, column: usize) -> Click {
        self.targets
            .iter()
            .rev()
            .find(|t| t.row == row as isize && t.columns.contains(&column))
            .map_or(Click::Nothing, |t| t.click.clone())
    }

    /// Draws a box over the frame at a row and column, keeping what's around it.
    pub fn overlay(&mut self, drawn: Drawn, top: usize, left: usize) {
        for (index, line) in drawn.lines.iter().enumerate() {
            if let Some(row) = self.lines.get_mut(top + index) {
                *row = row.overlaid(line, left);
            }
        }
        self.targets
            .extend(drawn.targets.into_iter().map(|t| Target {
                row: t.row + top as isize,
                columns: (t.columns.start + left)..(t.columns.end + left),
                click: t.click,
            }));
        if let Some(caret) = drawn.caret
            && (caret.is_visible || self.caret.is_none_or(|c| !c.is_visible))
        {
            self.caret = Some(Caret {
                row: caret.row + top,
                column: caret.column + left,
                is_visible: caret.is_visible,
            });
        }
    }
}

/// A box's or a strip's lines, clickable parts and caret, counted from its top left corner.
#[derive(Debug, Clone, Default)]
pub struct Drawn {
    pub lines: Vec<Line>,
    pub targets: Vec<Target>,
    pub caret: Option<Caret>,
}

/// A box with a rounded border and a title, holding lines with their clickable parts and a
/// caret. The keys and the detail beside them are each one; every dialog is one, drawn over
/// the dimmed screen.
#[derive(Debug, Clone)]
pub struct Panel {
    pub title: String,
    /// The border's style: the accent for the keys, a hairline for the detail and dialogs, bad
    /// for delete and uninstall.
    pub border: Style,
    pub title_style: Style,
    /// Added to every cell, border included: `RAISED` for a dialog.
    pub surface: Style,
    /// The width with the border.
    pub width: usize,
    /// Shown at the right end of the top border, such as the number of keys.
    pub corner: Option<Line>,
    /// Shown at the right end of the bottom border, such as how far the list has scrolled.
    pub footnote: Option<Line>,
    pub lines: Vec<Line>,
    /// Lines held at the bottom of the box, under whatever the body leaves empty.
    pinned: Vec<Line>,
    pinned_targets: Vec<Target>,
    rules: BTreeSet<usize>,
    /// Lines with the focus bar beside them, in the column after the left border.
    bars: BTreeSet<usize>,
    pub targets: Vec<Target>,
    pub caret: Option<Caret>,
}

impl Panel {
    pub fn new(title: impl Into<String>, border: Style, width: usize) -> Self {
        Self {
            title: title.into(),
            border,
            title_style: Style::STRONG,
            surface: Style::NONE,
            width: width.max(12),
            corner: None,
            footnote: None,
            lines: Vec::new(),
            pinned: Vec::new(),
            pinned_targets: Vec::new(),
            rules: BTreeSet::new(),
            bars: BTreeSet::new(),
            targets: Vec::new(),
            caret: None,
        }
    }

    /// The columns inside the border and its padding.
    pub fn inner(&self) -> usize {
        self.width - 4
    }

    pub fn next(&self) -> usize {
        self.lines.len()
    }

    /// Adds a line; with `bar`, the focus bar sits beside it, as beside a focused field.
    pub fn add(&mut self, line: Line, click: Option<Click>, bar: bool) {
        if let Some(click) = click {
            self.mark(0..self.inner(), click);
        }
        if bar {
            self.bars.insert(self.next());
        }
        self.lines.push(line);
    }

    pub fn push(&mut self, line: Line) {
        self.add(line, None, false);
    }

    /// A line across the box, joined to the border.
    pub fn add_rule(&mut self) {
        self.rules.insert(self.next());
        self.lines.push(Line::new());
    }

    /// Adds a line at the bottom of the box, below the body, with clickable columns.
    pub fn pin(&mut self, line: Line) {
        self.pinned.push(line);
    }

    /// Marks columns of the line about to be added.
    pub fn mark(&mut self, columns: Range<usize>, click: Click) {
        self.targets.push(Target {
            row: self.next() as isize,
            columns,
            click,
        });
    }

    pub fn set_caret(&mut self, column: usize, visible: bool) {
        if !visible && self.caret.is_some_and(|c| c.is_visible) {
            return;
        }
        self.caret = Some(Caret {
            row: self.next(),
            column,
            is_visible: visible,
        });
    }

    /// A text field: one flat tinted line across the box. A hidden value shows as dots and a
    /// count. The focused field has the focus bar beside it and the caret.
    pub fn add_field(
        &mut self,
        input: &crate::text_input::TextInput,
        is_secret: bool,
        placeholder: &str,
        is_focused: bool,
        click: Option<Click>,
    ) {
        let room = self.inner() - 2;
        let mut content = Line::new();
        let mut caret_column = 0;
        if input.is_empty() {
            content.add(crate::style::fit(placeholder, room), Style::QUIET);
        } else if is_secret {
            let count = format!("  {} characters", input.count());
            let dots = input
                .count()
                .min(4.max(room.saturating_sub(count.chars().count() + 1)));
            content.add("•".repeat(dots), Style::NONE);
            content.add(count, Style::QUIET);
            caret_column = dots;
        } else {
            let (shown, caret) = input.visible(room);
            content.add(shown, Style::NONE);
            caret_column = caret;
        }
        let mut field = Line::text(" ", Style::INPUT);
        for span in content.spans {
            field.add(span.text, span.style | Style::INPUT);
        }
        let inner = self.inner();
        if field.width() < inner {
            field.add(" ".repeat(inner - field.width()), Style::INPUT);
        }
        if is_focused {
            self.set_caret(1 + caret_column, true);
        }
        self.add(field, click, is_focused);
    }

    /// Buttons at the right end of a line.
    pub fn add_buttons(&mut self, buttons: Vec<(String, Style, Click)>) {
        let total: usize = buttons
            .iter()
            .map(|(label, _, _)| label.chars().count() + 2)
            .sum::<usize>()
            + 2 * buttons.len().saturating_sub(1);
        let mut line = Line::new();
        line.pad(self.inner().saturating_sub(total));
        for (index, (label, style, click)) in buttons.into_iter().enumerate() {
            if index > 0 {
                line.add("  ", Style::NONE);
            }
            let start = line.width();
            line.add(format!(" {label} "), style);
            let end = line.width();
            self.mark(start..end, click);
        }
        self.lines.push(line);
    }

    /// The box's lines, clickable parts and caret, counted from its top left corner. With
    /// `height`, the body is cut or padded so the box is exactly that tall.
    pub fn drawn(&self, height: Option<usize>) -> Drawn {
        let mut body = self.lines.clone();
        if let Some(height) = height {
            let room = height.saturating_sub(2 + self.pinned.len());
            body.truncate(room);
            while body.len() < room {
                body.push(Line::new());
            }
        }
        let body_count = body.len();
        body.extend(self.pinned.iter().cloned());
        let mut all_targets: Vec<Target> = self
            .targets
            .iter()
            .filter(|t| (t.row as usize) < body_count)
            .cloned()
            .collect();
        all_targets.extend(self.pinned_targets.iter().map(|t| Target {
            row: t.row + body_count as isize,
            columns: t.columns.clone(),
            click: t.click.clone(),
        }));
        let width = self.width;
        let border = self.border;
        let mut drawn = Vec::new();
        let mut top = Line::text("╭─ ", border);
        top.add(self.title.clone(), self.title_style);
        top.add(" ", border);
        let corner_width = self.corner.as_ref().map_or(0, |c| c.width() + 2);
        let fill = width.saturating_sub(top.width() + 1 + corner_width + 1);
        top.add("─".repeat(fill), border);
        if let Some(corner) = &self.corner {
            top.add(" ", border);
            top.spans.extend(corner.spans.iter().cloned());
            top.add(" ", border);
        }
        top.pad(width.saturating_sub(2));
        top.add("─╮", border);
        drawn.push(top.truncated(width));
        let inner = self.inner();
        for (index, line) in body.iter().enumerate() {
            if self.rules.contains(&index) {
                drawn.push(Line::text(format!("├{}┤", "─".repeat(width - 2)), border));
                continue;
            }
            let mut row = Line::text("│", border);
            let bar = self.bars.contains(&index);
            row.add(
                if bar { "┃" } else { " " },
                if bar { Style::ACCENT } else { Style::NONE },
            );
            let mut content = line.truncated(inner);
            content.pad(inner);
            row.spans.extend(content.spans);
            row.add(" │", border);
            drawn.push(row);
        }
        let mut bottom = Line::text("╰", border);
        let foot_width = self.footnote.as_ref().map_or(0, |f| f.width() + 2);
        bottom.add("─".repeat(width.saturating_sub(2 + foot_width + 1)), border);
        if let Some(footnote) = &self.footnote {
            bottom.add(" ", border);
            bottom.spans.extend(footnote.spans.iter().cloned());
            bottom.add(" ", border);
        }
        bottom.pad(width.saturating_sub(2));
        bottom.add("─╯", border);
        drawn.push(bottom.truncated(width));
        if !self.surface.is_empty() {
            drawn = drawn
                .into_iter()
                .map(|line| line.styled(self.surface))
                .collect();
        }
        let rows = drawn.len() - 2;
        Drawn {
            lines: drawn,
            targets: all_targets
                .into_iter()
                .filter(|t| (t.row as usize) < rows)
                .map(|t| Target {
                    row: t.row + 1,
                    columns: (t.columns.start + 2)..(t.columns.end + 2),
                    click: t.click,
                })
                .collect(),
            caret: self.caret.filter(|c| c.row < rows).map(|c| Caret {
                row: c.row + 1,
                column: c.column + 2,
                is_visible: c.is_visible,
            }),
        }
    }
}

impl Line {
    /// The cells from `range`, keeping their styles.
    pub fn slice(&self, range: Range<usize>) -> Line {
        let mut result = Line::new();
        let mut column = 0;
        for span in &self.spans {
            let length = span.text.chars().count();
            let end = column + length;
            let low = range.start.max(column);
            let high = range.end.min(end);
            if low < high {
                let piece: String = span
                    .text
                    .chars()
                    .skip(low - column)
                    .take(high - low)
                    .collect();
                result.add(piece, span.style);
            }
            column = end;
        }
        result
    }

    /// This line with `other` drawn over it from `column`.
    pub fn overlaid(&self, other: &Line, column: usize) -> Line {
        let mut result = self.slice(0..column);
        result.pad(column);
        result.spans.extend(other.spans.iter().cloned());
        let end = column + other.width();
        if self.width() > end {
            result.spans.extend(self.slice(end..self.width()).spans);
        }
        result
    }

    /// This line with `style` added to the cells in `range`.
    pub fn adding(&self, style: Style, range: Range<usize>) -> Line {
        let end = self.width().max(range.end);
        let mut padded = self.clone();
        padded.pad(end);
        let mut result = padded.slice(0..range.start);
        for span in padded.slice(range.clone()).spans {
            result.add(span.text, span.style | style);
        }
        result.spans.extend(padded.slice(range.end..end).spans);
        result
    }

    /// The line as it looks behind a dialog: faint and flat on a darker surface.
    pub fn dimmed(&self) -> Line {
        Line::from_spans(
            self.spans
                .iter()
                .map(|s| Span {
                    text: s.text.clone(),
                    style: Style::FAINT | Style::SCRIM,
                })
                .collect(),
        )
    }
}
