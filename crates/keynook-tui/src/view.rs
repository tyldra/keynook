//! Turns the screen's state into lines of styled text, for any size.

use crate::screen::{Mode, Prompt, Row, Screen};

/// How a piece of text looks. The terminal's own colours carry these, so the view follows
/// its theme; without colour, symbols and weight still tell states apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Dim,
    Strong,
    Accent,
    Good,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub tone: Tone,
}

pub type Line = Vec<Span>;

fn span(text: impl Into<String>, tone: Tone) -> Span {
    Span {
        text: text.into(),
        tone,
    }
}

/// The text of a line, for tests and width checks.
pub fn text(line: &Line) -> String {
    line.iter().map(|s| s.text.as_str()).collect()
}

fn width_of(line: &Line) -> usize {
    line.iter().map(|s| s.text.chars().count()).sum()
}

/// Cuts a line to `width` characters, ending in … when it had to.
fn fit(mut line: Line, width: usize) -> Line {
    if width_of(&line) <= width {
        return line;
    }
    let mut left = width.saturating_sub(1);
    let mut out = Vec::new();
    for mut piece in line.drain(..) {
        let count = piece.text.chars().count();
        if count <= left {
            left -= count;
            out.push(piece);
            continue;
        }
        piece.text = piece.text.chars().take(left).collect();
        out.push(piece);
        break;
    }
    out.push(span("…", Tone::Dim));
    out
}

/// Every line of the screen at `width` by `height`.
pub fn render(screen: &mut Screen, width: usize, height: usize) -> Vec<Line> {
    let height = height.max(4);
    let mut lines: Vec<Line> = Vec::with_capacity(height);

    let mut header = vec![span(" keynook", Tone::Strong)];
    if let Some(project) = &screen.project {
        header.push(span(format!("  {}", project.name()), Tone::Plain));
    }
    if !screen.access.is_empty() {
        header.push(span(format!("  {}", screen.access), Tone::Dim));
    }
    if screen.revealed.is_some() {
        header.push(span("  ◆ values shown", Tone::Warn));
    }
    lines.push(fit(header, width));
    lines.push(Vec::new());

    let footer = footer(screen, width);
    let body_height = height.saturating_sub(2 + footer.len() + 1);
    let body = match screen.mode {
        Mode::Settings { selected } => settings(screen, selected),
        _ => list(screen, body_height),
    };
    for line in body.into_iter().take(body_height) {
        lines.push(fit(line, width));
    }
    while lines.len() < height - footer.len() {
        lines.push(Vec::new());
    }
    for line in footer {
        lines.push(fit(line, width));
    }
    lines
}

fn list(screen: &mut Screen, height: usize) -> Vec<Line> {
    if height == 0 {
        return Vec::new();
    }
    if screen.selected < screen.top {
        screen.top = screen.selected.saturating_sub(1);
    } else if screen.selected >= screen.top + height {
        screen.top = screen.selected + 1 - height;
    }
    let name_width = screen
        .rows
        .iter()
        .filter_map(Row::key)
        .map(|k| k.as_str().len())
        .max()
        .unwrap_or(0)
        .min(36);
    let mut lines = Vec::new();
    for (index, row) in screen.rows.iter().enumerate().skip(screen.top).take(height) {
        let selected =
            index == screen.selected && matches!(screen.mode, Mode::Browse | Mode::Search);
        let marker = if selected {
            span(" › ", Tone::Accent)
        } else {
            span("   ", Tone::Plain)
        };
        let name_tone = if selected { Tone::Strong } else { Tone::Plain };
        let line = match row {
            Row::Heading(title) => vec![span(format!("   {title}"), Tone::Dim)],
            Row::Blank if screen.rows.len() <= 2 => {
                vec![span("   No keys yet. Press a to add one.", Tone::Dim)]
            }
            Row::Blank => Vec::new(),
            Row::Need { name, key, present } => {
                let (symbol, tone) = if *present {
                    ("● ", Tone::Good)
                } else {
                    ("○ ", Tone::Warn)
                };
                let mut line = vec![
                    marker,
                    span(symbol, tone),
                    span(format!("{:<name_width$}", name.as_str()), name_tone),
                    span("  ", Tone::Plain),
                ];
                if *present {
                    line.push(detail(screen, key));
                    if key != name {
                        line.push(span(format!("  from {key}"), Tone::Dim));
                    }
                } else if key != name {
                    line.push(span(format!("{key} missing · enter to add"), Tone::Warn));
                } else {
                    line.push(span("missing · enter to add", Tone::Warn));
                }
                line
            }
            Row::Key(key) => vec![
                marker,
                span("  ", Tone::Plain),
                span(format!("{:<name_width$}", key.as_str()), name_tone),
                span("  ", Tone::Plain),
                detail(screen, key),
            ],
        };
        lines.push(line);
    }
    lines
}

/// A key's hint, or its value while it is on show.
fn detail(screen: &Screen, key: &keynook_core::KeyName) -> Span {
    if let Some(value) = screen.revealed.as_ref().and_then(|shown| shown.get(key)) {
        return span(value.exposed(), Tone::Accent);
    }
    span(
        screen.hints.get(key).cloned().unwrap_or_default(),
        Tone::Dim,
    )
}

fn settings(screen: &Screen, selected: usize) -> Vec<Line> {
    let mut lines = vec![vec![span("   Settings", Tone::Dim)]];
    let rows = screen.settings_rows();
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    for (index, (label, value)) in rows.iter().enumerate() {
        let chosen = index == selected;
        lines.push(vec![
            if chosen {
                span(" › ", Tone::Accent)
            } else {
                span("   ", Tone::Plain)
            },
            span(
                format!("{label:<width$}  "),
                if chosen { Tone::Strong } else { Tone::Plain },
            ),
            span(value.clone(), Tone::Accent),
        ]);
    }
    lines
}

fn hints(pairs: &[(&str, &str)], width: usize) -> Line {
    let mut line: Line = vec![span(" ", Tone::Plain)];
    for (key, label) in pairs {
        let piece = width_of(&line) + key.len() + label.len() + 3;
        if piece > width {
            break;
        }
        line.push(span(*key, Tone::Plain));
        line.push(span(format!(" {label}  "), Tone::Dim));
    }
    line
}

fn footer(screen: &Screen, width: usize) -> Vec<Line> {
    let tab = if screen.revealed.is_some() {
        "hide values"
    } else {
        "show values"
    };
    if let Some((message, error)) = &screen.message {
        return vec![vec![span(
            format!(" {message}"),
            if *error { Tone::Error } else { Tone::Good },
        )]];
    }
    match &screen.mode {
        Mode::Search => vec![vec![
            span(" / ", Tone::Accent),
            span(screen.search.clone(), Tone::Plain),
            span("▏", Tone::Accent),
        ]],
        Mode::Prompt { prompt, text } => {
            let (label, shown) = match prompt {
                Prompt::NewName => ("Name".to_owned(), text.clone()),
                Prompt::Value { name, .. } => (
                    format!("Value for {name}"),
                    "•".repeat(text.chars().count()),
                ),
                Prompt::Rename(old) => (format!("Rename {old} to"), text.clone()),
            };
            vec![
                vec![
                    span(format!(" {label}  "), Tone::Strong),
                    span(shown, Tone::Plain),
                    span("▏", Tone::Accent),
                ],
                hints(&[("enter", "save"), ("esc", "cancel")], width),
            ]
        }
        Mode::ConfirmDelete(name) => vec![
            vec![
                span(format!(" Delete {name}? "), Tone::Warn),
                span("Its value can't be recovered.", Tone::Dim),
            ],
            hints(&[("y", "delete"), ("any key", "keep")], width),
        ],
        Mode::Settings { .. } => vec![hints(
            &[("↑↓", "move"), ("enter", "change"), ("esc", "back")],
            width,
        )],
        Mode::Browse if screen.help => vec![
            hints(
                &[
                    ("tab", tab),
                    ("enter", "copy"),
                    ("e", "edit"),
                    ("r", "rename"),
                    ("d", "delete"),
                ],
                width,
            ),
            hints(
                &[
                    ("a", "add"),
                    ("/", "search"),
                    ("s", "settings"),
                    ("?", "fewer"),
                    ("q", "quit"),
                ],
                width,
            ),
        ],
        Mode::Browse => vec![hints(
            &[
                ("tab", tab),
                ("a", "add"),
                ("enter", "copy"),
                ("e", "edit"),
                ("/", "search"),
                ("s", "settings"),
                ("?", "more"),
                ("q", "quit"),
            ],
            width,
        )],
    }
}
