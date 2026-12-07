//! Turns the screen's state into lines of styled text, for any size.

use crossterm::event::KeyCode;

use crate::screen::{Hit, Mode, Prompt, Row, SETTINGS_ROWS, Screen, Target, WELCOME_ROWS};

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

/// The widest the card grows, frame included, so lines stay easy to read on a wide screen.
const CARD: usize = 112;
/// The tallest it grows; on a taller screen it sits in the middle.
const CARD_HEIGHT: usize = 34;

/// Every line of the screen at `width` by `height`: the view in a centred card with a
/// thin frame, the header and the hints set apart by rules, or across the whole terminal
/// when it is too small for one.
pub fn render(screen: &mut Screen, width: usize, height: usize) -> Vec<Line> {
    // Below this the card would only take room from the list and its hints.
    if width < 110 || height < 16 {
        return canvas(screen, width, height);
    }
    let outer = width.saturating_sub(4).min(CARD);
    let inner = outer - 6;
    let left = (width - outer) / 2;
    // A blank line above and below, the two edges and the two rules.
    let card_height = height.saturating_sub(2).min(CARD_HEIGHT);
    let top = (height - card_height) / 2;
    let content = canvas(screen, inner, card_height - 4);
    let last = content.len().saturating_sub(1);
    // Where canvas line `i` lands: past the top edge, and past each rule above it.
    let place = |i: usize| top + 1 + i + usize::from(i >= 1) + usize::from(i >= last);
    let x0 = left + 3;
    for hit in &mut screen.hits {
        hit.y = place(hit.y);
        hit.x = hit.x.start + x0..hit.x.end + x0;
    }
    let pad = |n: usize| span(" ".repeat(n), Tone::Plain);
    let edge = |text: String| span(text, Tone::Dim);
    let rule = |l: char, r: char| vec![pad(left), edge(format!("{l}{}{r}", "─".repeat(outer - 2)))];
    let mut lines = vec![Vec::new(); top];
    lines.push(rule('╭', '╮'));
    for (index, line) in content.into_iter().enumerate() {
        if index == 1 || index == last {
            lines.push(rule('├', '┤'));
        }
        let used = width_of(&line);
        let mut row = vec![pad(left), edge("│  ".into())];
        row.extend(line);
        row.push(pad(inner.saturating_sub(used)));
        row.push(edge("  │".into()));
        lines.push(row);
    }
    lines.push(rule('╰', '╯'));
    while lines.len() < height {
        lines.push(Vec::new());
    }
    lines
}

/// The view itself, `width` by `height`, wherever it is drawn.
fn canvas(screen: &mut Screen, width: usize, height: usize) -> Vec<Line> {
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
    match screen.shared.len() {
        0 => {}
        1 => header.push(span("  ◆ 1 key shared everywhere", Tone::Accent)),
        n => header.push(span(
            format!("  ◆ {n} keys shared everywhere"),
            Tone::Accent,
        )),
    }
    lines.push(fit(header, width));
    let search = search_line(screen);
    let searching = !search.is_empty();
    lines.push(fit(search, width));
    if searching {
        // Room between the search and the list it narrows.
        lines.push(Vec::new());
    }

    let footer = footer(screen, width);
    let body_height = height.saturating_sub(lines.len() + footer.len() + 1);
    let body = list(screen, body_height);
    let mut hits = Vec::new();
    let list_top = lines.len();
    for (offset, line) in body.into_iter().take(body_height).enumerate() {
        let index = screen.top + offset;
        if screen
            .rows
            .get(index)
            .is_some_and(|row| row.key().is_some())
        {
            hits.push(Hit {
                y: list_top + offset,
                x: 0..width,
                target: Target::Row(index),
            });
        }
        lines.push(fit(line, width));
    }
    while lines.len() < height - footer.len() {
        lines.push(Vec::new());
    }
    for line in footer {
        let line = fit(line, width);
        hits.extend(key_hits(&line, lines.len(), 0));
        lines.push(line);
    }
    let choices = match screen.mode {
        Mode::Settings { .. } => SETTINGS_ROWS,
        Mode::Welcome { .. } => WELCOME_ROWS,
        _ => 0,
    };
    match panel(screen) {
        Some(panel) => {
            // With a panel open only the panel answers clicks.
            let (lines, panel_hits) = with_panel(lines, panel, width, choices);
            screen.hits = panel_hits;
            lines
        }
        None => {
            screen.hits = hits;
            lines
        }
    }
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
        let hovered = screen.hover_row == Some(index) && screen.mode == Mode::Browse;
        let marker = if selected {
            span(" › ", Tone::Accent)
        } else if hovered {
            span(" › ", Tone::Dim)
        } else {
            span("   ", Tone::Plain)
        };
        let name_tone = if selected || hovered {
            Tone::Strong
        } else {
            Tone::Plain
        };
        let line = match row {
            Row::Heading(title) => vec![span(format!("   {title}"), Tone::Dim)],
            Row::Blank => Vec::new(),
            Row::Empty if screen.search.is_empty() => vec![
                span("   No keys yet. Press ", Tone::Dim),
                span("a", Tone::Plain),
                span(" to add one, or run ", Tone::Dim),
                span("keynook scan", Tone::Plain),
                span(" to bring yours in.", Tone::Dim),
            ],
            Row::Empty if screen.rows.len() <= 2 => {
                vec![span("   Nothing matches.", Tone::Dim)]
            }
            Row::Empty => Vec::new(),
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
                    if screen.shared.contains(key) {
                        line.push(span("  ◆ shared", Tone::Accent));
                    }
                } else if key != name {
                    line.push(span(format!("{key} missing · enter to add"), Tone::Warn));
                } else {
                    line.push(span("missing · enter to add", Tone::Warn));
                }
                line
            }
            Row::Key(key) => {
                let mut line = vec![
                    marker,
                    span("  ", Tone::Plain),
                    span(format!("{:<name_width$}", key.as_str()), name_tone),
                    span("  ", Tone::Plain),
                    detail(screen, key),
                ];
                if screen.shared.contains(key) {
                    line.push(span("  ◆ shared", Tone::Accent));
                }
                line
            }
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
    let rows = screen.settings_rows();
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    rows.iter()
        .enumerate()
        .map(|(index, (label, value))| {
            let chosen = index == selected;
            vec![
                if chosen {
                    span("› ", Tone::Accent)
                } else {
                    span("  ", Tone::Plain)
                },
                span(
                    format!("{label:<width$}   "),
                    if chosen { Tone::Strong } else { Tone::Plain },
                ),
                span(value.clone(), Tone::Accent),
            ]
        })
        .collect()
}

fn welcome(screen: &Screen, selected: usize) -> Vec<Line> {
    let agents = match &screen.agents_set_up {
        Some(done) => vec![span(format!("● {done}"), Tone::Good)],
        None => Vec::new(),
    };
    let choices = [
        ("Add your first key", Vec::new()),
        ("Set up coding agents", agents),
        ("Go to my keys", Vec::new()),
    ];
    let width = choices
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let mut lines = vec![
        vec![span(
            format!(
                "Your keys stay in your {}. A project gets them",
                screen.store_name
            ),
            Tone::Dim,
        )],
        vec![span(
            "only when you start a command through Keynook:",
            Tone::Dim,
        )],
        Vec::new(),
        vec![span("  keynook run -- npm run dev", Tone::Plain)],
        Vec::new(),
    ];
    for (index, (label, after)) in choices.into_iter().enumerate() {
        let chosen = index == selected;
        let mut line = vec![
            if chosen {
                span("› ", Tone::Accent)
            } else {
                span("  ", Tone::Plain)
            },
            span(
                format!("{label:<width$}   "),
                if chosen { Tone::Strong } else { Tone::Plain },
            ),
        ];
        line.extend(after);
        lines.push(line);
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
    // w says what it would do to the selected key, so the footer shows its state too.
    let share = if screen
        .selected_key()
        .is_some_and(|key| screen.shared.contains(key))
    {
        "unshare"
    } else {
        "share"
    };
    match &screen.mode {
        Mode::Search => vec![hints(
            &[("↑↓", "move"), ("enter", "done"), ("esc", "clear")],
            width,
        )],
        Mode::Prompt { .. } | Mode::ConfirmDelete(_) | Mode::ConfirmShare { .. } => {
            vec![main_hints(tab, share, width)]
        }
        Mode::Settings { .. } | Mode::Welcome { .. } => vec![main_hints(tab, share, width)],
        Mode::Browse if screen.help => vec![
            hints(
                &[
                    ("tab", tab),
                    ("enter", "copy"),
                    ("e", "edit"),
                    ("r", "rename"),
                    ("d", "delete"),
                    ("w", share),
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
        Mode::Browse => vec![main_hints(tab, share, width)],
    }
}

fn main_hints(tab: &str, share: &str, width: usize) -> Line {
    // In the order shown, each with how much it matters: on a narrow terminal the least
    // important go first, and `?` lists everything.
    let all = [
        (("tab", tab), 6),
        (("a", "add"), 3),
        (("enter", "copy"), 4),
        (("e", "edit"), 8),
        (("d", "delete"), 7),
        (("w", share), 5),
        (("/", "search"), 9),
        (("s", "settings"), 2),
        (("?", "more"), 1),
        (("q", "quit"), 0),
    ];
    let mut keep: Vec<usize> = Vec::new();
    let mut by_rank: Vec<usize> = (0..all.len()).collect();
    by_rank.sort_by_key(|&i| all[i].1);
    for i in by_rank {
        let mut trial = keep.clone();
        trial.push(i);
        trial.sort_unstable();
        let pairs: Vec<_> = trial.iter().map(|&j| all[j].0).collect();
        if width_of(&hints(&pairs, usize::MAX)) <= width {
            keep = trial;
        }
    }
    let pairs: Vec<_> = keep.iter().map(|&j| all[j].0).collect();
    hints(&pairs, usize::MAX)
}

/// What a panel says: its title, its lines, and the keys at its foot.
struct Panel {
    title: String,
    body: Vec<Line>,
    keys: Vec<(&'static str, &'static str)>,
}

const LABEL: usize = 7;

fn field(label: &str, value: Vec<Span>) -> Line {
    let mut line = vec![span(format!("{label:<LABEL$}"), Tone::Dim)];
    line.extend(value);
    line
}

fn typing(text: String) -> Vec<Span> {
    vec![span(text, Tone::Plain), span("▏", Tone::Accent)]
}

fn panel(screen: &Screen) -> Option<Panel> {
    match &screen.mode {
        Mode::Prompt { prompt, text } => Some(match prompt {
            Prompt::NewName => Panel {
                title: "New key".into(),
                body: vec![
                    field("Name", typing(text.clone())),
                    field("Value", vec![span("next", Tone::Dim)]),
                ],
                keys: vec![("enter", "next"), ("esc", "cancel")],
            },
            Prompt::Value {
                name,
                new: true,
                share,
            } => Panel {
                title: "New key".into(),
                body: vec![
                    field("Name", vec![span(name.to_string(), Tone::Plain)]),
                    field("Value", typing("•".repeat(text.chars().count()))),
                    field(
                        "Share",
                        if *share {
                            vec![
                                span("◆ yes", Tone::Accent),
                                span("  every new terminal and app gets it", Tone::Dim),
                            ]
                        } else {
                            vec![
                                span("no", Tone::Plain),
                                span("  only through keynook run", Tone::Dim),
                            ]
                        },
                    ),
                ],
                keys: vec![("enter", "save"), ("tab", "share"), ("esc", "cancel")],
            },
            Prompt::Value {
                name, new: false, ..
            } => Panel {
                title: format!("Edit {name}"),
                body: vec![
                    field("Value", typing("•".repeat(text.chars().count()))),
                    vec![span("Replaces the stored value.", Tone::Dim)],
                ],
                keys: vec![("enter", "save"), ("esc", "cancel")],
            },
            Prompt::Rename(old) => Panel {
                title: format!("Rename {old}"),
                body: vec![field("To", typing(text.clone()))],
                keys: vec![("enter", "rename"), ("esc", "cancel")],
            },
        }),
        Mode::Settings { selected } => Some(Panel {
            title: "Settings".into(),
            body: settings(screen, *selected),
            keys: vec![("↑↓", "move"), ("enter", "change"), ("esc", "close")],
        }),
        Mode::Welcome { selected } => Some(Panel {
            title: "Welcome to Keynook".into(),
            body: welcome(screen, *selected),
            keys: vec![("↑↓", "move"), ("enter", "choose"), ("esc", "close")],
        }),
        Mode::ConfirmShare { name, share: true } => Some(Panel {
            title: format!("Share {name} everywhere"),
            body: vec![
                vec![span(
                    "Every new terminal and app you open gets it,",
                    Tone::Dim,
                )],
                vec![span(
                    "coding agents included. You approve first.",
                    Tone::Dim,
                )],
            ],
            keys: vec![("y", "share"), ("esc", "cancel")],
        }),
        Mode::ConfirmShare { name, share: false } => Some(Panel {
            title: format!("Stop sharing {name}"),
            body: vec![vec![span(
                "New terminals and apps won't get it.",
                Tone::Dim,
            )]],
            keys: vec![("y", "stop sharing"), ("esc", "keep")],
        }),
        Mode::ConfirmDelete(name) => Some(Panel {
            title: format!("Delete {name}"),
            body: vec![vec![span("Its value can't be recovered.", Tone::Dim)]],
            keys: vec![("y", "delete"), ("esc", "keep")],
        }),
        _ => None,
    }
}

/// A panel's keys line: `y share   esc cancel`.
fn panel_keys(keys: &[(&str, &str)]) -> Line {
    let mut line = Vec::new();
    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            line.push(span("   ", Tone::Plain));
        }
        let tone = if *key == "y" {
            Tone::Error
        } else {
            Tone::Plain
        };
        line.push(span(*key, tone));
        line.push(span(format!(" {label}"), Tone::Dim));
    }
    line
}

/// The keys an open panel's hints name, in order, for moving among them with the arrows.
pub(crate) fn panel_key_codes(screen: &Screen) -> Vec<KeyCode> {
    panel(screen)
        .map(|panel| {
            panel
                .keys
                .iter()
                .filter_map(|(key, _)| key_code(key))
                .collect()
        })
        .unwrap_or_default()
}

/// The key a hint names, for clicks on it.
fn key_code(key: &str) -> Option<KeyCode> {
    match key {
        "tab" => Some(KeyCode::Tab),
        "enter" => Some(KeyCode::Enter),
        "esc" => Some(KeyCode::Esc),
        _ => {
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(KeyCode::Char(c)),
                _ => None,
            }
        }
    }
}

/// Where each `key label` hint in `line` sits, `left` columns in on screen line `y`.
fn key_hits(line: &Line, y: usize, left: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut x = left;
    let mut pieces = line.iter().peekable();
    while let Some(piece) = pieces.next() {
        let width = piece.text.chars().count();
        if let Some(code) = key_code(piece.text.trim())
            && piece.tone != Tone::Dim
            && let Some(label) = pieces.peek().filter(|l| l.text.starts_with(' '))
        {
            let label_width = label.text.trim_end().chars().count();
            hits.push(Hit {
                y,
                x: x..x + width + label_width,
                target: Target::Key(code),
            });
        }
        x += width;
    }
    hits
}

/// The panel's lines, framed, `inner` columns wide inside.
fn framed(panel: Panel, inner: usize) -> Vec<Line> {
    let edge = |text: String| span(text, Tone::Dim);
    let row = |content: Line| {
        let mut line = vec![edge("│  ".into())];
        let content = fit(content, inner);
        let used = width_of(&content);
        line.extend(content);
        line.push(span(" ".repeat(inner.saturating_sub(used)), Tone::Plain));
        line.push(edge("  │".into()));
        line
    };
    let mut lines = vec![vec![edge(format!("╭{}╮", "─".repeat(inner + 4)))]];
    lines.push(row(Vec::new()));
    lines.push(row(vec![span(panel.title, Tone::Strong)]));
    lines.push(row(Vec::new()));
    for line in panel.body {
        lines.push(row(line));
    }
    lines.push(row(Vec::new()));
    lines.push(row(panel_keys(&panel.keys)));
    lines.push(row(Vec::new()));
    lines.push(vec![edge(format!("╰{}╯", "─".repeat(inner + 4)))]);
    lines
}

/// Puts `insert` over `line` from column `left`, keeping what lies to its left.
fn splice(line: &Line, left: usize, insert: &Line) -> Line {
    let mut cells: Vec<(char, Tone)> = line
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.tone)))
        .collect();
    let new: Vec<(char, Tone)> = insert
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.tone)))
        .collect();
    // What lay to the right goes behind the panel too: a stray tail reads as noise.
    cells.resize(left + new.len(), (' ', Tone::Plain));
    cells.splice(left..left + new.len(), new);
    let mut out: Line = Vec::new();
    for (c, tone) in cells {
        match out.last_mut() {
            Some(last) if last.tone == tone => last.text.push(c),
            _ => out.push(span(c.to_string(), tone)),
        }
    }
    out
}

/// Dims everything behind a panel, then draws the panel in the middle.
fn with_panel(
    mut lines: Vec<Line>,
    panel: Panel,
    width: usize,
    choices: usize,
) -> (Vec<Line>, Vec<Hit>) {
    for line in &mut lines {
        for piece in line.iter_mut() {
            piece.tone = Tone::Dim;
        }
    }
    // As wide as the widest line needs, from 42 columns up, inside the screen.
    let widest = panel.body.iter().map(width_of).max().unwrap_or(0);
    let inner = widest.max(42).min(width.saturating_sub(12)).max(10);
    // A clear margin, so the dimmed list doesn't run into the frame.
    let margin = 2;
    let outer = inner + 6 + margin * 2;
    let blank = vec![span(" ".repeat(outer), Tone::Plain)];
    let body_lines = panel.body.len();
    let keys_line = panel_keys(&panel.keys);
    let mut boxed = vec![blank.clone()];
    for row in framed(panel, inner) {
        let mut padded = vec![span(" ".repeat(margin), Tone::Plain)];
        padded.extend(row);
        padded.push(span(" ".repeat(margin), Tone::Plain));
        boxed.push(padded);
    }
    boxed.push(blank);
    let top = lines.len().saturating_sub(boxed.len()) / 2;
    let left = width.saturating_sub(outer) / 2;
    for (offset, row) in boxed.iter().enumerate() {
        if let Some(line) = lines.get_mut(top + offset) {
            *line = fit(splice(line, left, row), width);
        }
    }
    // Rows inside: a blank, the top edge, a blank, the title, a blank, then the body.
    let content_left = left + margin + 3;
    let body_top = top + 5;
    let mut hits = Vec::new();
    for choice in 0..choices.min(body_lines) {
        hits.push(Hit {
            y: body_top + body_lines - choices + choice,
            x: content_left..content_left + inner,
            target: Target::Choice(choice),
        });
    }
    hits.extend(key_hits(
        &keys_line,
        body_top + body_lines + 1,
        content_left,
    ));
    for y in top..top + boxed.len() {
        hits.push(Hit {
            y,
            x: left..left + outer,
            target: Target::Panel,
        });
    }
    (lines, hits)
}

/// The line under the header: the search while it's open or narrowing the list, else blank.
fn search_line(screen: &Screen) -> Line {
    match screen.mode {
        Mode::Search => vec![
            span("   / ", Tone::Accent),
            span(screen.search.clone(), Tone::Strong),
            span("▏", Tone::Accent),
        ],
        _ if !screen.search.is_empty() => vec![
            span("   / ", Tone::Dim),
            span(screen.search.clone(), Tone::Plain),
            span("   esc clears", Tone::Dim),
        ],
        _ => Vec::new(),
    }
}
