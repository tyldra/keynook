//! Turns the screen's state into lines of styled text, for any size.

use crate::screen::{Mode, Page, Prompt, Row, Screen};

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
    /// A profile's name as a small tag, such as the one in use; reversed without colour.
    Chip,
    /// The selected row's name: bold, in the accent colour.
    Selected,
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

/// Shortens the span at `index` in the middle, with …, so the line fits `width` and what
/// follows it (where a key comes from, ◆ shared) stays in view. A value's start says what
/// kind of key it is and its end which one, so both stay.
fn fit_middle(mut line: Line, index: usize, width: usize) -> Line {
    let over = width_of(&line).saturating_sub(width);
    let Some(piece) = line.get(index) else {
        return line;
    };
    let count = piece.text.chars().count();
    // With too little left to show a useful start and end, fit cuts the line at its end.
    if over == 0 || count < over + 8 {
        return line;
    }
    let keep = count - over - 1;
    let end = (keep / 3).min(8);
    let head: String = piece.text.chars().take(keep - end).collect();
    let tail: String = piece.text.chars().skip(count - end).collect();
    let tone = piece.tone;
    line.splice(
        index..=index,
        [span(head, tone), span("…", Tone::Dim), span(tail, tone)],
    );
    line
}

/// The widest the card grows, frame included, so lines stay easy to read on a wide screen.
const CARD: usize = 124;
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
    let keys_page = screen.page == Page::Keys;
    if !keys_page {
        header.push(span("  Profiles", Tone::Plain));
    }
    if let Some(project) = screen.project.as_ref().filter(|_| keys_page) {
        header.push(span(format!("  {}", project.name()), Tone::Plain));
    }
    if let Some(environment) = screen.environment.as_ref().filter(|_| keys_page) {
        // The one in use, then the others; prod says it asks, in words, not colour alone.
        header.push(span("  ", Tone::Plain));
        header.push(span(format!(" {environment} "), Tone::Chip));
        if environment.is_protected() {
            header.push(span(" asks each time", Tone::Warn));
        }
        let others: Vec<String> = screen
            .environments
            .iter()
            .filter(|e| *e != environment)
            .map(ToString::to_string)
            .collect();
        if !others.is_empty() {
            header.push(span(format!(" {}", others.join(" · ")), Tone::Dim));
        }
    }
    if screen.shell && keys_page {
        header.push(span("  shells load keys", Tone::Dim));
    }
    if !screen.access.is_empty() {
        header.push(span(format!("  {}", screen.access), Tone::Dim));
    }
    if screen.revealed.is_some() {
        header.push(span("  ◆ values shown", Tone::Warn));
    }
    match screen.shared.len() {
        _ if !keys_page => {}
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
    let body = list(screen, width, body_height);
    for line in body.into_iter().take(body_height) {
        lines.push(fit(line, width));
    }
    while lines.len() < height - footer.len() {
        lines.push(Vec::new());
    }
    for line in footer {
        lines.push(fit(line, width));
    }
    match panel(screen) {
        Some(panel) => with_panel(lines, panel, width, nudge(screen.shake)),
        None => lines,
    }
}

fn list(screen: &mut Screen, width: usize, height: usize) -> Vec<Line> {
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
    // On the Profiles page, the profiles line up, and so do the values under them.
    let profile_width = screen
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Profile { place, .. } => Some(place.profile.as_str().len()),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let value_width = screen
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::ProfileKey { name, .. } => Some(name.as_str().len()),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .min(36);
    // The hints line up too, so the tags after them (profile, shared, →) form a column.
    let hint_width = screen
        .hints
        .values()
        .chain(screen.environment_hints.values())
        .map(|hint| hint.chars().count())
        .max()
        .unwrap_or(0)
        .min(28);
    let mut lines = Vec::new();
    for (index, row) in screen.rows.iter().enumerate().skip(screen.top).take(height) {
        let selected =
            index == screen.selected && matches!(screen.mode, Mode::Browse | Mode::Search);
        // The selected row: a rail on its left, its name in the accent colour, and its
        // details as bright as the names, while the other rows' stay dim.
        let marker = if selected {
            span(" ▌ ", Tone::Accent)
        } else {
            span("   ", Tone::Plain)
        };
        let name_tone = if selected {
            Tone::Selected
        } else {
            Tone::Plain
        };
        let mut line = match row {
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
            Row::Need {
                name,
                key,
                present,
                environment: Some(environment),
            } if *present => {
                let mut line = vec![
                    marker,
                    span("● ", Tone::Good),
                    span(format!("{:<name_width$}", name.as_str()), name_tone),
                    span("  ", Tone::Plain),
                ];
                let value = line.len();
                line.push(environment_detail(screen, name, hint_width));
                line.push(span("  ", Tone::Plain));
                line.push(span(format!(" {environment} "), Tone::Chip));
                let _ = key;
                fit_middle(line, value, width)
            }
            Row::Need {
                name, key, present, ..
            } => {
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
                    let value = line.len();
                    line.push(detail(screen, key, hint_width));
                    if key != name {
                        line.push(span(format!("  → {key}"), Tone::Dim));
                    }
                    if screen.shared.contains(key) {
                        line.push(span("  ◆ shared", Tone::Accent));
                    }
                    fit_middle(line, value, width)
                } else if key != name {
                    line.push(span(format!("{key} missing · enter to add"), Tone::Warn));
                    line
                } else {
                    line.push(span("missing · enter to add", Tone::Warn));
                    line
                }
            }
            Row::Project { project, folder } => vec![
                span(format!("   {}", project.name()), Tone::Strong),
                span(format!("  {folder}"), Tone::Dim),
            ],
            Row::Profile {
                place,
                keys,
                current,
            } => {
                let mut line = vec![
                    marker,
                    if *current {
                        span("● ", Tone::Accent)
                    } else {
                        span("○ ", Tone::Dim)
                    },
                    span(
                        format!("{:<profile_width$}  ", place.profile.as_str()),
                        name_tone,
                    ),
                    span(
                        match keys {
                            0 => "no keys · a to add one".to_owned(),
                            1 => "1 key".to_owned(),
                            n => format!("{n} keys"),
                        },
                        Tone::Dim,
                    ),
                ];
                if *current {
                    line.push(span("  in use", Tone::Accent));
                }
                if place.profile.is_protected() {
                    line.push(span("  asks every time", Tone::Warn));
                }
                line
            }
            Row::ProfileKey { place, name, hint } => {
                let shown = screen.revealed.as_ref().and(screen.revealed_profiles.get(&(
                    place.project.id.clone(),
                    place.profile.clone(),
                    name.clone(),
                )));
                let line = vec![
                    marker,
                    span("    ", Tone::Plain),
                    span(format!("{:<value_width$}", name.as_str()), name_tone),
                    span("  ", Tone::Plain),
                    match shown {
                        Some(value) => span(value.exposed(), Tone::Accent),
                        None => span(hint.clone(), Tone::Dim),
                    },
                ];
                fit_middle(line, 4, width)
            }
            Row::Note(note) => vec![span(format!("   {note}"), Tone::Dim)],
            Row::Key(key) => {
                let mut line = vec![
                    marker,
                    span("  ", Tone::Plain),
                    span(format!("{:<name_width$}", key.as_str()), name_tone),
                    span("  ", Tone::Plain),
                    detail(screen, key, hint_width),
                ];
                if screen.shared.contains(key) {
                    line.push(span("  ◆ shared", Tone::Accent));
                }
                fit_middle(line, 4, width)
            }
        };
        if selected {
            for piece in line.iter_mut().filter(|piece| piece.tone == Tone::Dim) {
                piece.tone = Tone::Plain;
            }
        }
        lines.push(line);
    }
    lines
}

/// A profile value's hint, or the value while it is on show.
fn environment_detail(screen: &Screen, name: &keynook_core::KeyName, pad: usize) -> Span {
    if let Some(value) = screen
        .revealed
        .as_ref()
        .and(screen.revealed_environment.get(name))
    {
        return span(value.exposed(), Tone::Accent);
    }
    let hint = screen
        .environment_hints
        .get(name)
        .cloned()
        .unwrap_or_default();
    span(format!("{hint:<pad$}"), Tone::Dim)
}

/// A key's hint, or its value while it is on show.
fn detail(screen: &Screen, key: &keynook_core::KeyName, pad: usize) -> Span {
    if let Some(value) = screen.revealed.as_ref().and_then(|shown| shown.get(key)) {
        return span(value.exposed(), Tone::Accent);
    }
    let hint = screen.hints.get(key).cloned().unwrap_or_default();
    span(format!("{hint:<pad$}"), Tone::Dim)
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
        Mode::Prompt { .. }
        | Mode::ConfirmDelete(..)
        | Mode::ConfirmShare { .. }
        | Mode::ConfirmUninstall => vec![page_hints(screen, tab, share, width)],
        Mode::Settings { .. } | Mode::Welcome { .. } | Mode::ConfirmRemoveProfile(..) => {
            vec![page_hints(screen, tab, share, width)]
        }
        Mode::Browse if screen.help && screen.page == Page::Profiles => vec![
            hints(
                &[
                    ("tab", tab),
                    ("enter", "use or copy"),
                    ("e", "edit"),
                    ("r", "rename"),
                    ("d", "delete"),
                    ("a", "add key"),
                ],
                width,
            ),
            hints(
                &[
                    ("n", "new profile"),
                    ("p", "keys"),
                    ("s", "settings"),
                    ("?", "fewer"),
                    ("q", "quit"),
                ],
                width,
            ),
        ],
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
                    ("p", "profiles"),
                    ("/", "search"),
                    ("s", "settings"),
                    ("?", "fewer"),
                    ("q", "quit"),
                ],
                width,
            ),
        ],
        Mode::Browse => vec![page_hints(screen, tab, share, width)],
    }
}

type Hint<'a> = ((&'a str, &'a str), u8);

/// The hints on the last line, for the page on show and the row selected.
fn page_hints(screen: &Screen, tab: &str, share: &str, width: usize) -> Line {
    if screen.page == Page::Keys {
        return split_hints(
            &[
                (("enter", "copy"), 4),
                (("e", "edit"), 8),
                (("r", "rename"), 9),
                (("d", "delete"), 7),
                (("w", share), 5),
            ],
            &[
                (("tab", tab), 6),
                (("a", "add"), 3),
                (("p", "profiles"), 3),
                (("/", "search"), 10),
                (("s", "settings"), 2),
                (("?", "more"), 1),
                (("q", "quit"), 0),
            ],
            width,
        );
    }
    let selected: &[Hint] = match screen.selected_row() {
        Some(Row::Profile { current: false, .. }) => &[
            (("enter", "use"), 4),
            (("a", "add key"), 5),
            (("r", "rename"), 10),
            (("d", "delete"), 7),
        ],
        Some(Row::Profile { .. }) => &[
            (("a", "add key"), 5),
            (("r", "rename"), 10),
            (("d", "delete"), 7),
        ],
        Some(Row::ProfileKey { .. }) => &[
            (("enter", "copy"), 4),
            (("e", "edit"), 8),
            (("r", "rename"), 10),
            (("d", "delete"), 7),
            (("a", "add"), 5),
        ],
        _ => &[],
    };
    split_hints(
        selected,
        &[
            (("tab", tab), 6),
            (("n", "new profile"), 3),
            (("p", "keys"), 2),
            (("s", "settings"), 9),
            (("?", "more"), 1),
            (("q", "quit"), 0),
        ],
        width,
    )
}

fn split_hints(selected: &[Hint], general: &[Hint], width: usize) -> Line {
    // Two groups: on the left what acts on the selected row, on the right the rest, with
    // the room between them. Each hint has a rank: on a narrow terminal the highest go
    // first, and `?` lists everything.
    let all: Vec<_> = selected.iter().chain(general).collect();
    let line = |keep: &[usize]| {
        let pick = |from: std::ops::Range<usize>| -> Vec<_> {
            keep.iter()
                .filter(|i| from.contains(i))
                .map(|&i| all[i].0)
                .collect()
        };
        // The right group ends flush with the edge, one column in, as the left starts.
        let mut right = hints(&pick(selected.len()..all.len()), usize::MAX);
        right.remove(0);
        if let Some(last) = right.last_mut() {
            last.text = format!("{} ", last.text.trim_end());
        }
        (hints(&pick(0..selected.len()), usize::MAX), right)
    };
    let mut by_rank: Vec<usize> = (0..all.len()).collect();
    by_rank.sort_by_key(|&i| all[i].1);
    let mut keep: Vec<usize> = Vec::new();
    for i in by_rank {
        let mut trial = keep.clone();
        trial.push(i);
        trial.sort_unstable();
        let (left, right) = line(&trial);
        // At least three columns between the groups.
        if width_of(&left) + 3 + width_of(&right) <= width {
            keep = trial;
        }
    }
    let (mut left, right) = line(&keep);
    let gap = width.saturating_sub(width_of(&left) + width_of(&right));
    left.push(span(" ".repeat(gap), Tone::Plain));
    left.extend(right);
    left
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

/// The New key panel on your keys: every place the key can go in a row, ● on the chosen
/// one, and what that means under it.
fn new_key_panel(
    screen: &Screen,
    name: Vec<Span>,
    value: Vec<Span>,
    (share, place): (bool, Option<&crate::screen::Place>),
    enter: &'static str,
) -> Panel {
    let chosen = place.map(|p| &p.profile);
    let means = |share: bool, profile: Option<&keynook_core::project::EnvName>| match profile {
        _ if share => "every new terminal and app gets it".to_owned(),
        Some(profile) => format!("only this project's {profile}, under this name"),
        None => "only through keynook run".to_owned(),
    };
    let places = screen.places();
    let mut row = Vec::new();
    for (index, (s, p)) in places.iter().enumerate() {
        if index > 0 {
            row.push(span("  ", Tone::Plain));
        }
        let label = match p {
            _ if *s => "shared".to_owned(),
            Some(profile) => profile.to_string(),
            None => "private".to_owned(),
        };
        if *s == share && p.as_ref() == chosen {
            row.push(span(format!("● {label}"), Tone::Accent));
        } else {
            row.push(span(format!("○ {label}"), Tone::Dim));
        }
    }
    // As wide as the longest meaning, so tab doesn't resize the panel.
    let width = places
        .iter()
        .map(|(s, p)| means(*s, p.as_ref()).chars().count())
        .max()
        .unwrap_or(0);
    Panel {
        title: "New key".into(),
        body: vec![
            field("Name", name),
            field("Value", value),
            field("Where", row),
            field(
                "",
                vec![span(format!("{:<width$}", means(share, chosen)), Tone::Dim)],
            ),
        ],
        keys: vec![("enter", enter), ("tab", "place"), ("esc", "cancel")],
    }
}

/// The project's profiles in a row, ● on the one a new key goes in.
fn profile_choice(screen: &Screen, place: &crate::screen::Place) -> Vec<Span> {
    let mut line = Vec::new();
    for (index, profile) in screen.profiles_of(&place.project).into_iter().enumerate() {
        if index > 0 {
            line.push(span("  ", Tone::Plain));
        }
        if *profile == place.profile {
            line.push(span(format!("● {profile}"), Tone::Accent));
        } else {
            line.push(span(format!("○ {profile}"), Tone::Dim));
        }
    }
    line
}

/// The New key panel on the Profiles page: the profile it goes in, and what tab does.
fn profile_key_panel(
    screen: &Screen,
    place: &crate::screen::Place,
    name: Vec<Span>,
    value: Vec<Span>,
    enter: &'static str,
) -> Panel {
    // "Profile" is wider than the other panels' labels, so these take a wider column.
    let field = |label: &str, spans: Vec<Span>| {
        let mut line = vec![span(format!("{label:<9}"), Tone::Dim)];
        line.extend(spans);
        line
    };
    let body = vec![
        field("Name", name),
        field("Value", value),
        field("Profile", profile_choice(screen, place)),
    ];
    let mut keys = vec![("enter", enter)];
    if screen.profiles_of(&place.project).len() > 1 {
        keys.push(("tab", "profile"));
    }
    keys.push(("esc", "cancel"));
    Panel {
        title: format!("New key in {}", place.project.name()),
        body,
        keys,
    }
}

fn typing(text: String) -> Vec<Span> {
    vec![span(text, Tone::Plain), span("▏", Tone::Accent)]
}

fn panel(screen: &Screen) -> Option<Panel> {
    match &screen.mode {
        Mode::Prompt { prompt, text } => Some(match prompt {
            Prompt::NewName { share, place } => new_key_panel(
                screen,
                typing(text.clone()),
                vec![span("next", Tone::Dim)],
                (*share, place.as_ref()),
                "next",
            ),
            Prompt::RenameProfileKey(place, old) => Panel {
                title: format!("Rename {old} in {}", place.profile),
                body: vec![field("To", typing(text.clone()))],
                keys: vec![("enter", "rename"), ("esc", "cancel")],
            },
            Prompt::RenameProfile(place) => Panel {
                title: format!("Rename the {} profile", place.profile),
                body: vec![
                    field("To", typing(text.clone())),
                    Vec::new(),
                    vec![span("Its values move with it.", Tone::Dim)],
                ],
                keys: vec![("enter", "rename"), ("esc", "cancel")],
            },
            Prompt::Value {
                name,
                new: true,
                place: Some(place),
                ..
            } if screen.page == Page::Profiles => profile_key_panel(
                screen,
                place,
                vec![span(name.to_string(), Tone::Plain)],
                typing("•".repeat(text.chars().count())),
                "save",
            ),
            Prompt::Value {
                name,
                new: true,
                share,
                place,
            } => new_key_panel(
                screen,
                vec![span(name.to_string(), Tone::Plain)],
                typing("•".repeat(text.chars().count())),
                (*share, place.as_ref()),
                "save",
            ),
            Prompt::Value {
                name,
                new: false,
                place: Some(place),
                ..
            } => Panel {
                title: format!("Edit {name} in {}", place.profile),
                body: vec![
                    field("Value", typing("•".repeat(text.chars().count()))),
                    vec![span(
                        format!("Replaces the value {} holds.", place.profile),
                        Tone::Dim,
                    )],
                ],
                keys: vec![("enter", "save"), ("esc", "cancel")],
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
            Prompt::NewProfileKey(place) => profile_key_panel(
                screen,
                place,
                typing(text.clone()),
                vec![span("next", Tone::Dim)],
                "next",
            ),
            Prompt::NewProfile(project) => Panel {
                title: format!("New profile for {}", project.name()),
                body: vec![
                    field("Name", typing(text.clone())),
                    Vec::new(),
                    vec![span("Such as dev, qa, staging or prod.", Tone::Dim)],
                    vec![span("prod and live ask you every time.", Tone::Dim)],
                ],
                keys: vec![("enter", "make"), ("esc", "cancel")],
            },
        }),
        Mode::ConfirmRemoveProfile(place, keys) => {
            let profile = &place.profile;
            Some(Panel {
                title: format!("Delete the {profile} profile of {}", place.project.name()),
                body: vec![
                    vec![span(
                        match keys {
                            0 => "It holds no values.".to_owned(),
                            1 => "Its 1 value can't be recovered.".to_owned(),
                            n => format!("Its {n} values can't be recovered."),
                        },
                        Tone::Dim,
                    )],
                    vec![span("Your own keys stay.", Tone::Dim)],
                ],
                keys: vec![("y", "delete"), ("esc", "keep")],
            })
        }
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
        Mode::ConfirmDelete(name, None) => Some(Panel {
            title: format!("Delete {name}"),
            body: vec![vec![span("Its value can't be recovered.", Tone::Dim)]],
            keys: vec![("y", "delete"), ("esc", "keep")],
        }),
        Mode::ConfirmDelete(name, Some(place)) => Some(Panel {
            title: format!("Delete {name} from {}", place.profile),
            body: vec![vec![span(
                "Its value there can't be recovered; your own key stays.",
                Tone::Dim,
            )]],
            keys: vec![("y", "delete"), ("esc", "keep")],
        }),
        Mode::ConfirmUninstall => Some(Panel {
            title: "Uninstall Keynook".into(),
            body: vec![
                vec![span(
                    "Saves an encrypted backup first, then deletes every key",
                    Tone::Dim,
                )],
                vec![span(
                    format!(
                        "and profile value from the {}, the agent skill,",
                        screen.store_name
                    ),
                    Tone::Dim,
                )],
                vec![span("the shell block and Keynook itself.", Tone::Dim)],
            ],
            keys: vec![("y", "uninstall"), ("esc", "keep")],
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
    // The keys sit centred under the body.
    let keys = panel_keys(&panel.keys);
    let mut centred = vec![span(
        " ".repeat(inner.saturating_sub(width_of(&keys)) / 2),
        Tone::Plain,
    )];
    centred.extend(keys);
    lines.push(row(centred));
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
fn with_panel(mut lines: Vec<Line>, panel: Panel, width: usize, nudge: isize) -> Vec<Line> {
    for line in &mut lines {
        for piece in line.iter_mut() {
            piece.tone = Tone::Dim;
        }
    }
    // As wide as the widest line needs, from 42 columns up, inside the screen.
    let widest = panel
        .body
        .iter()
        .chain(std::iter::once(&panel_keys(&panel.keys)))
        .map(width_of)
        .max()
        .unwrap_or(0);
    let inner = widest.max(42).min(width.saturating_sub(12)).max(10);
    // A clear margin, so the dimmed list doesn't run into the frame.
    let margin = 2;
    let outer = inner + 6 + margin * 2;
    let blank = vec![span(" ".repeat(outer), Tone::Plain)];
    let mut boxed = vec![blank.clone()];
    for row in framed(panel, inner) {
        let mut padded = vec![span(" ".repeat(margin), Tone::Plain)];
        padded.extend(row);
        padded.push(span(" ".repeat(margin), Tone::Plain));
        boxed.push(padded);
    }
    boxed.push(blank);
    let top = lines.len().saturating_sub(boxed.len()) / 2;
    let left = width
        .saturating_sub(outer)
        .div_ceil(2)
        .saturating_add_signed(nudge)
        .min(width.saturating_sub(outer));
    for (offset, row) in boxed.iter().enumerate() {
        if let Some(line) = lines.get_mut(top + offset) {
            *line = fit(splice(line, left, row), width);
        }
    }
    lines
}

/// How far a shaking panel sits from its place, by the frames left: a short, fading
/// side to side.
fn nudge(shake: u8) -> isize {
    match shake {
        6 | 4 => 2,
        5 | 3 => -2,
        2 => 1,
        1 => -1,
        _ => 0,
    }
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
