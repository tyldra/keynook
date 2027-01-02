//! Turns the screen's state into lines of styled text, for any size.
//!
//! One layout for every page: a page bar, the search, the list in three columns (name,
//! value, tag) with a rail on the selected row, then a rule and the keys, what acts on the
//! selected row on the left and the rest on the right. A panel is the same in small.

use keynook_core::release_notes::ReleaseNotes;
use keynook_core::{KeyName, SecretValue};

use crate::screen::{
    Hint, MIN_PASSPHRASE, Mode, Page, Place, Progress, Prompt, Row, SETTINGS_ROWS, Screen,
};

/// How a piece of text looks. The terminal's own colours carry these, so the view follows
/// its theme; without colour, symbols, words and weight still tell states apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Dim,
    Strong,
    Accent,
    Good,
    Warn,
    Error,
    /// A profile's name as a small tag, such as the default one; reversed without colour.
    Chip,
    /// The selected row's name: bold, in the accent colour.
    Selected,
    /// What deletes something, selected or as a panel's title: bold red.
    Danger,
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

/// `text` padded to `width` characters, with at least one space after it.
fn pad(text: &str, width: usize) -> String {
    let count = text.chars().count();
    format!("{text}{}", " ".repeat(width.saturating_sub(count).max(1)))
}

/// `left` and `right` across `width`, with the room between them.
fn spread(width: usize, mut left: Line, right: Line) -> Line {
    let gap = width
        .saturating_sub(width_of(&left) + width_of(&right))
        .max(1);
    left.push(span(" ".repeat(gap), Tone::Plain));
    left.extend(right);
    left
}

/// The smallest terminal the view draws in.
pub const MIN_WIDTH: usize = 72;
pub const MIN_HEIGHT: usize = 18;
/// The name column, rail included.
const NAME: usize = 30;

/// The value column: wider on a wide terminal.
fn value_width(width: usize) -> usize {
    if width >= 100 { 30 } else { 22 }
}

/// Every line of the screen at `width` by `height`.
pub fn render(screen: &mut Screen, width: usize, height: usize) -> Vec<Line> {
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        let mut lines = vec![fit(
            vec![span(
                format!(
                    "Make the window at least {MIN_WIDTH} by {MIN_HEIGHT} (it is {width} by {height})."
                ),
                Tone::Plain,
            )],
            width,
        )];
        lines.resize(height.max(1), Vec::new());
        return lines;
    }
    let (body, selected) = match screen.page {
        Page::Settings => settings(screen),
        _ => list(screen, width),
    };
    // Above: a blank line, the page bar, and the search with air around it while there is
    // one. Below: the rule, the keys and a blank line.
    let air = air(height);
    let mut head = vec![Vec::new(), page_bar(screen, width)];
    if matches!(screen.mode, Mode::Search) || !screen.search.is_empty() {
        head.extend(std::iter::repeat_n(Vec::new(), air));
        head.push(search_line(screen, width));
    }
    head.extend(std::iter::repeat_n(Vec::new(), air));
    let room = height - head.len() - 3;
    // The selected row stays in view, with a little of what follows it.
    let top = (selected + 3).saturating_sub(room);
    let mut body: Vec<Line> = body.into_iter().skip(top).take(room).collect();
    body.resize(room, Vec::new());
    if let Some((message, error)) = &screen.message {
        body[room - 1] = vec![span(
            format!("    {message}"),
            if *error { Tone::Error } else { Tone::Good },
        )];
    }
    let mut lines = head;
    lines.extend(body);
    lines.push(vec![span(
        format!("  {}", "─".repeat(width - 4)),
        Tone::Dim,
    )]);
    lines.push(footer(screen, width));
    lines.push(Vec::new());
    let lines: Vec<Line> = lines.into_iter().map(|line| fit(line, width)).collect();
    match panel(screen, height - FRAME) {
        Some(panel) => with_panel(lines, panel, width, nudge(screen.shake)),
        None => lines,
    }
}

/// The pages, the one on show bright; on the right the project's profiles, the default as
/// a chip, and a warning while values show. A narrow window keeps only the default.
fn page_bar(screen: &Screen, width: usize) -> Line {
    let mut left = vec![span("    ", Tone::Plain)];
    for (index, page) in Page::ALL.iter().enumerate() {
        if index > 0 {
            left.push(span("   ", Tone::Plain));
        }
        let label = match page {
            Page::Keys => screen
                .project
                .as_ref()
                .map_or_else(|| "Keys".to_owned(), |project| project.name()),
            Page::Profiles => "Profiles".to_owned(),
            Page::Settings => "Settings".to_owned(),
        };
        let tone = if *page == screen.page {
            Tone::Selected
        } else {
            Tone::Dim
        };
        left.push(span(label, tone));
    }
    let mut right = Vec::new();
    if screen.revealed.is_some() {
        right.push(span("values showing   ", Tone::Warn));
    }
    if let Some(default) = screen
        .environment
        .as_ref()
        .filter(|_| screen.page != Page::Settings)
    {
        let mut every = vec![span("profiles ", Tone::Dim)];
        for (index, profile) in screen.environments.iter().enumerate() {
            if index > 0 {
                every.push(span(" ", Tone::Plain));
            }
            let tone = if profile == default {
                Tone::Chip
            } else {
                Tone::Dim
            };
            every.push(span(format!(" {profile} "), tone));
        }
        if width_of(&left) + width_of(&right) + width_of(&every) + 8 <= width {
            right.extend(every);
        } else {
            right.push(span("default ", Tone::Dim));
            right.push(span(format!(" {default} "), Tone::Chip));
        }
    }
    right.push(span("    ", Tone::Plain));
    spread(width, left, right)
}

/// Blank lines between the page bar, the search and the list: more in a tall window.
fn air(height: usize) -> usize {
    if height >= 40 { 2 } else { 1 }
}

/// The search, while it's open or narrowing the list: what's typed, and on the right how
/// many rows it leaves, updated with each key.
fn search_line(screen: &Screen, width: usize) -> Line {
    let typing = matches!(screen.mode, Mode::Search);
    let mut left = if typing {
        vec![
            span("    / ", Tone::Accent),
            span(screen.search.clone(), Tone::Strong),
            span("▏", Tone::Accent),
        ]
    } else {
        vec![
            span("    / ", Tone::Dim),
            span(screen.search.clone(), Tone::Plain),
        ]
    };
    if typing && screen.search.is_empty() {
        left.push(span("type part of a name", Tone::Dim));
    }
    let mut right = Vec::new();
    if !screen.search.is_empty() {
        let found = screen.rows.iter().filter(|row| row.selectable()).count();
        right.push(match found {
            0 => span("no matches", Tone::Warn),
            1 => span("1 match", Tone::Dim),
            n => span(format!("{n} matches"), Tone::Dim),
        });
        if !typing {
            right.push(span("   esc clears", Tone::Dim));
        }
    }
    right.push(span("    ", Tone::Plain));
    spread(width, left, right)
}

fn rail(selected: bool, danger: bool) -> Span {
    match (selected, danger) {
        (true, true) => span("  ▌ ", Tone::Error),
        (true, false) => span("  ▌ ", Tone::Accent),
        _ => span("    ", Tone::Plain),
    }
}

/// A value as the list shows it: dots as long as about half the value, then its last four
/// characters when it is long enough to show them; the value itself while values show.
fn value_cell(hint: Option<&Hint>, shown: Option<&SecretValue>, width: usize) -> Span {
    if let Some(value) = shown {
        return span(
            pad(&shorten(value.exposed(), width - 2), width),
            Tone::Plain,
        );
    }
    let text = match hint {
        Some(Hint::Value(hint)) => {
            let ending = hint.ending.clone().unwrap_or_default();
            let tail = ending.chars().count();
            let dots = hint
                .length
                .div_ceil(2)
                .saturating_sub(tail)
                .min(width.saturating_sub(2 + tail))
                .max(2);
            format!("{}{ending}", "•".repeat(dots))
        }
        Some(Hint::Gone) => "gone".to_owned(),
        Some(Hint::Unreadable) => "can't read".to_owned(),
        None => String::new(),
    };
    span(pad(&text, width), Tone::Dim)
}

/// Shortens `text` in the middle to `width`: a value's start says what kind of key
/// it is and its end which one, so both stay.
fn shorten(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        return text.to_owned();
    }
    let keep = width.saturating_sub(1);
    let end = (keep / 3).min(8);
    let head: String = text.chars().take(keep - end).collect();
    let tail: String = text.chars().skip(count - end).collect();
    format!("{head}…{tail}")
}

/// The Keys and Profiles pages, and the line the selected row is on.
fn list(screen: &Screen, width: usize) -> (Vec<Line>, usize) {
    let values = value_width(width);
    let browsing = matches!(screen.mode, Mode::Browse | Mode::Search);
    let mut lines = Vec::new();
    let mut at = 0;
    for (index, row) in screen.rows.iter().enumerate() {
        let selected = browsing && index == screen.selected && row.selectable();
        let name_tone = if selected {
            Tone::Selected
        } else {
            Tone::Plain
        };
        let mut line = match row {
            Row::Need { name, .. } => vec![
                rail(selected, false),
                span(pad(name.as_str(), NAME), name_tone),
                span(pad("missing", values), Tone::Warn),
                span("enter adds it", Tone::Dim),
            ],
            Row::Key(key) => {
                let shown = screen.revealed.as_ref().and_then(|shown| shown.get(key));
                vec![
                    rail(selected, false),
                    span(pad(key.as_str(), NAME), name_tone),
                    value_cell(screen.hints.get(key), shown, values),
                    tag(screen, key),
                ]
            }
            Row::Blank => Vec::new(),
            Row::Empty if screen.search.is_empty() => vec![span(
                "    You keep no keys yet. Press a to add your first, or run keynook scan to bring yours in.",
                Tone::Dim,
            )],
            Row::Empty => vec![span(
                format!("    No key matches {}.", screen.search),
                Tone::Dim,
            )],
            Row::Project { project, folder } => vec![
                span(format!("    {}", project.name()), Tone::Strong),
                span(format!("  {folder}"), Tone::Dim),
            ],
            Row::Profile {
                place,
                keys,
                missing,
                ..
            } => vec![
                rail(selected, false),
                span(
                    pad(place.profile.as_str(), NAME),
                    if selected {
                        Tone::Selected
                    } else {
                        Tone::Strong
                    },
                ),
                span(" ".repeat(values), Tone::Plain),
                match missing {
                    0 => span("ready", Tone::Good),
                    n => span(format!("{n} missing"), Tone::Warn),
                },
                span(
                    match keys {
                        1 => "   1 value".to_owned(),
                        n => format!("   {n} values"),
                    },
                    Tone::Dim,
                ),
            ],
            Row::ProfileKey { place, name, hint } => {
                let shown = screen.revealed.as_ref().and(screen.revealed_profiles.get(&(
                    place.project.id.clone(),
                    place.profile.clone(),
                    name.clone(),
                )));
                vec![
                    rail(selected, false),
                    span(format!("  {}", pad(name.as_str(), NAME - 2)), name_tone),
                    value_cell(Some(hint), shown, values),
                ]
            }
            Row::Note(note) => vec![span(format!("    {note}"), Tone::Dim)],
        };
        if selected {
            at = lines.len();
            for piece in line.iter_mut().filter(|piece| piece.tone == Tone::Dim) {
                piece.tone = Tone::Plain;
            }
        }
        lines.push(line);
    }
    (lines, at)
}

/// Where one of your keys goes: to every terminal and app, or only through keynook run.
fn tag(screen: &Screen, key: &KeyName) -> Span {
    if screen.shared.contains(key) {
        span("shared", Tone::Accent)
    } else {
        span("private", Tone::Dim)
    }
}

/// The first row that runs something rather than changing a setting.
const ACTIONS: usize = SETTINGS_ROWS - 3;

/// The Settings page, and the line the selected setting is on.
fn settings(screen: &Screen) -> (Vec<Line>, usize) {
    let browsing = matches!(screen.mode, Mode::Browse);
    let mut lines = Vec::new();
    let mut at = 0;
    for (index, (label, value)) in screen.settings_rows().iter().enumerate() {
        if index == ACTIONS {
            lines.push(Vec::new());
        }
        let selected = browsing && index == screen.setting;
        // Uninstalling is red, with a red rail, so it never reads as one more setting.
        let danger = index == SETTINGS_ROWS - 1;
        let label_tone = match (selected, danger) {
            (true, true) => Tone::Danger,
            (true, false) => Tone::Selected,
            (false, true) => Tone::Error,
            (false, false) => Tone::Plain,
        };
        let value = match value.as_str() {
            "on" => span("● on", Tone::Good),
            "off" => span("○ off", Tone::Dim),
            _ if danger => span(value.clone(), Tone::Error),
            _ if selected => span(value.clone(), Tone::Plain),
            _ => span(value.clone(), Tone::Dim),
        };
        if selected {
            at = lines.len();
        }
        lines.push(vec![
            rail(selected, danger),
            span(pad(label, 44), label_tone),
            value,
        ]);
    }
    (lines, at)
}

type Hints = Vec<(&'static str, String)>;

/// The keys on the last line: what acts on the selected row on the left, the rest on the
/// right. On a narrow terminal the least needed go first; `?` lists everything.
fn footer(screen: &Screen, width: usize) -> Line {
    let (mut left, mut right) = hints(screen);
    let words = |pairs: &Hints| -> Line {
        let mut line = Vec::new();
        for (index, (key, label)) in pairs.iter().enumerate() {
            if index > 0 {
                line.push(span("  ", Tone::Plain));
            }
            line.push(span(*key, Tone::Plain));
            line.push(span(format!(" {label}"), Tone::Dim));
        }
        line
    };
    let mut drop = ["tab", "p", "r", "e", "n", "w", "a", "s"].into_iter();
    while width_of(&words(&left)) + width_of(&words(&right)) + 10 > width {
        let Some(key) = drop.next() else { break };
        left.retain(|(k, _)| *k != key);
        right.retain(|(k, _)| *k != key);
    }
    let mut start = vec![span("    ", Tone::Plain)];
    start.extend(words(&left));
    let mut end = words(&right);
    end.push(span("    ", Tone::Plain));
    spread(width, start, end)
}

fn hints(screen: &Screen) -> (Hints, Hints) {
    let own = |pairs: &[(&'static str, &str)]| -> Hints {
        pairs.iter().map(|(k, l)| (*k, (*l).to_owned())).collect()
    };
    if screen.mode == Mode::Search {
        return (
            own(&[("↑ ↓", "move"), ("enter", "done")]),
            own(&[("esc", "clear")]),
        );
    }
    let tab = if screen.revealed.is_some() {
        "hide values"
    } else {
        "show values"
    };
    match screen.page {
        Page::Settings => {
            let enter = if screen.setting >= ACTIONS {
                "run"
            } else {
                "change"
            };
            (
                own(&[("enter", enter)]),
                own(&[
                    ("p", "profiles"),
                    ("esc", "back"),
                    ("?", "more"),
                    ("q", "quit"),
                ]),
            )
        }
        Page::Profiles => {
            let left = match screen.selected_row() {
                Some(Row::Profile { current, .. }) => {
                    let mut left = if *current {
                        Vec::new()
                    } else {
                        own(&[("enter", "make default")])
                    };
                    left.extend(own(&[("a", "add key"), ("r", "rename"), ("d", "delete")]));
                    left
                }
                Some(Row::ProfileKey { .. }) => own(&[
                    ("enter", "copy"),
                    ("e", "edit"),
                    ("r", "rename"),
                    ("d", "delete"),
                ]),
                _ => Vec::new(),
            };
            let right = own(&[
                ("tab", tab),
                ("n", "new profile"),
                ("s", "settings"),
                ("esc", "back"),
                ("?", "more"),
                ("q", "quit"),
            ]);
            (left, right)
        }
        Page::Keys => {
            let left = match screen.selected_row() {
                Some(Row::Need { .. }) => own(&[("enter", "add")]),
                Some(Row::Key(key)) => {
                    let share = if screen.shared.contains(key) {
                        "unshare"
                    } else {
                        "share"
                    };
                    own(&[
                        ("enter", "copy"),
                        ("e", "edit"),
                        ("r", "rename"),
                        ("d", "delete"),
                        ("w", share),
                    ])
                }
                _ => Vec::new(),
            };
            let right = own(&[
                ("tab", tab),
                ("a", "add"),
                ("p", "profiles"),
                ("s", "settings"),
                ("?", "more"),
                ("q", "quit"),
            ]);
            (left, right)
        }
    }
}

/// Every key, for `?`.
const HELP: [(&str, &str); 13] = [
    ("↑ ↓", "move"),
    ("← →", "next or previous page"),
    (
        "enter",
        "copy; add a missing key; make a profile the default",
    ),
    ("a e r d", "add, edit, rename, delete"),
    ("w", "share or stop sharing"),
    ("c", "copy"),
    ("n", "new profile"),
    ("tab", "show every value"),
    ("[ ]", "change the default profile"),
    ("/", "search this page"),
    ("p s", "profiles, settings"),
    ("esc", "back"),
    ("q", "quit"),
];

/// A panel is the page in small: its title, and where it applies on the right; the fields,
/// with the list's rail on the one being typed; then a rule and its keys, what goes ahead
/// on the left and esc on the right.
struct Panel {
    title: String,
    context: Line,
    body: Vec<Line>,
    go: Vec<(&'static str, String)>,
    back: Vec<(&'static str, &'static str)>,
    danger: bool,
}

const LABEL: usize = 12;

fn field(label: &str, value: Line, active: bool, danger: bool) -> Line {
    let lead = match (active, danger) {
        (true, true) => span(" ▌ ", Tone::Error),
        (true, false) => span(" ▌ ", Tone::Accent),
        _ => span("   ", Tone::Plain),
    };
    let mut line = vec![
        lead,
        span(
            pad(label, LABEL),
            if active { Tone::Plain } else { Tone::Dim },
        ),
    ];
    line.extend(value);
    line
}

/// A line of explanation, under the fields' values, or from the panel's edge with 0.
fn note(text: impl Into<String>, indent: usize) -> Line {
    vec![
        span(" ".repeat(3 + indent), Tone::Plain),
        span(text, Tone::Dim),
    ]
}

/// How wide a panel's sentences run: they fit the narrowest one.
const WRAP: usize = 52;
/// The lines a panel's frame, title and keys take around its body.
const FRAME: usize = 8;

/// `text` in lines of at most `width` characters, broken between words.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// What a version brings: what to do first, the summary, and up to `most` changes, as many as fit in
/// `room` lines.
fn release_notes(notes: &ReleaseNotes, most: usize, room: usize) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    if let Some(action) = &notes.action {
        let text = format!("Action needed: {action}");
        lines.extend(
            wrapped(&text, WRAP)
                .into_iter()
                .map(|line| vec![span("   ", Tone::Plain), span(line, Tone::Warn)]),
        );
        lines.push(Vec::new());
    }
    if let Some(about) = &notes.about {
        lines.extend(
            wrapped(about, WRAP)
                .into_iter()
                .map(|line| vec![span("   ", Tone::Plain), span(line, Tone::Plain)]),
        );
    }
    lines.truncate(room);
    for change in notes.changes.iter().take(most) {
        let words = wrapped(change, WRAP - 2);
        if lines.len() + words.len() > room {
            break;
        }
        lines.extend(words.into_iter().enumerate().map(|(index, line)| {
            let lead = if index == 0 { "   • " } else { "     " };
            vec![span(lead, Tone::Accent), span(line, Tone::Plain)]
        }));
    }
    lines
}

fn typing(text: &str, tone: Tone) -> Line {
    vec![span(text, tone), span("▏", Tone::Accent)]
}

fn chips<'a>(profiles: impl IntoIterator<Item = &'a str>, chosen: Option<&str>) -> Line {
    let mut line = Vec::new();
    for (index, profile) in profiles.into_iter().enumerate() {
        if index > 0 {
            line.push(span(" ", Tone::Plain));
        }
        let tone = if Some(profile) == chosen {
            Tone::Chip
        } else {
            Tone::Dim
        };
        line.push(span(format!(" {profile} "), tone));
    }
    line
}

/// A row as the list draws it when selected: rail, name, value and what follows.
fn listed(name: &str, value: Span, tail: Line, danger: bool) -> Line {
    let mut line = vec![
        span(" ▌ ", if danger { Tone::Error } else { Tone::Accent }),
        span(
            pad(name, NAME),
            if danger { Tone::Danger } else { Tone::Selected },
        ),
        value,
    ];
    line.extend(tail);
    line
}

/// One of your keys' value, as the list shows it.
fn own_value(screen: &Screen, name: &KeyName, width: usize) -> Span {
    value_cell(screen.hints.get(name), None, width)
}

/// A profile's value, as the Profiles page shows it.
fn profile_value(screen: &Screen, place: &Place, name: &KeyName, width: usize) -> Span {
    let hint = screen.rows.iter().find_map(|row| match row {
        Row::ProfileKey {
            place: p,
            name: n,
            hint,
        } if p == place && n == name => Some(hint),
        _ => None,
    });
    value_cell(hint, None, width)
}

/// The profiles of `project`, from the Profiles page, or for the project here.
fn profiles_of<'a>(screen: &'a Screen, project: &keynook_core::project::Project) -> Vec<&'a str> {
    let listed: Vec<&str> = screen
        .profiles_of(project)
        .into_iter()
        .map(|p| p.as_str())
        .collect();
    if !listed.is_empty() || screen.project.as_ref() != Some(project) {
        return listed;
    }
    screen.environments.iter().map(|p| p.as_str()).collect()
}

fn dim(text: impl Into<String>) -> Line {
    vec![span(text, Tone::Dim)]
}

/// The New key panel: its name, then its value, then where it goes.
fn new_key(screen: &Screen, name: Line, value: Line, on_name: bool, goes: Goes) -> Panel {
    let mut body = vec![
        field("Name", name, on_name, false),
        field("Value", value, !on_name, false),
        Vec::new(),
    ];
    let mut go = vec![("enter", if on_name { "next" } else { "save" }.to_owned())];
    let context = match goes {
        Goes::Mine(shared) => {
            let pick = vec![
                span("shared", if shared { Tone::Accent } else { Tone::Dim }),
                span("   ", Tone::Plain),
                span("private", if shared { Tone::Dim } else { Tone::Plain }),
            ];
            body.push(field("Share", pick, false, false));
            body.push(note(
                if shared {
                    "Every new terminal and app gets it."
                } else {
                    "Only keynook run hands it out."
                },
                LABEL,
            ));
            go.push(("tab", if shared { "private" } else { "shared" }.to_owned()));
            dim("your keys")
        }
        Goes::Profile(place) => {
            let profiles = profiles_of(screen, &place.project);
            body.push(field(
                "Profile",
                chips(profiles.iter().copied(), Some(place.profile.as_str())),
                false,
                false,
            ));
            body.push(note(
                format!(
                    "Goes in {}'s {} profile.",
                    place.project.name(),
                    place.profile
                ),
                LABEL,
            ));
            if profiles.len() > 1 {
                go.push(("tab", "profile".to_owned()));
            }
            dim(place.project.name())
        }
    };
    Panel {
        title: "New key".into(),
        context,
        body,
        go,
        back: vec![("esc", "cancel")],
        danger: false,
    }
}

enum Goes<'a> {
    /// One of your keys, shared or not.
    Mine(bool),
    Profile(&'a Place),
}

/// `room` is how many lines its body can have in this window.
fn panel(screen: &Screen, room: usize) -> Option<Panel> {
    let cancel = vec![("esc", "cancel")];
    let keep = vec![("esc", "keep")];
    let go = |key: &'static str, label: &str| vec![(key, label.to_owned())];
    let chip = |profile: &str| chips([profile], Some(profile));
    let dots = |text: &str| "•".repeat(text.chars().count());
    Some(match &screen.mode {
        Mode::Prompt { prompt, text } => match prompt {
            Prompt::NewName { share } => new_key(
                screen,
                typing(text, Tone::Selected),
                dim("then its value"),
                true,
                Goes::Mine(*share),
            ),
            Prompt::NewProfileKey(place) => new_key(
                screen,
                typing(text, Tone::Selected),
                dim("then its value"),
                true,
                Goes::Profile(place),
            ),
            Prompt::Value {
                name,
                new: true,
                place: Some(place),
                ..
            } => new_key(
                screen,
                vec![span(name.as_str(), Tone::Strong)],
                typing(&dots(text), Tone::Plain),
                false,
                Goes::Profile(place),
            ),
            Prompt::Value {
                name,
                new: true,
                share,
                ..
            } => new_key(
                screen,
                vec![span(name.as_str(), Tone::Strong)],
                typing(&dots(text), Tone::Plain),
                false,
                Goes::Mine(*share),
            ),
            Prompt::Value {
                name,
                new: false,
                place,
                ..
            } => {
                let (now, context, replaces) = match place {
                    Some(place) => (
                        profile_value(screen, place, name, 30),
                        chip(place.profile.as_str()),
                        format!("Replaces the value {} holds.", place.profile),
                    ),
                    None => (
                        own_value(screen, name, 30),
                        vec![tag(screen, name)],
                        "Replaces the stored value.".to_owned(),
                    ),
                };
                Panel {
                    title: format!("Edit {name}"),
                    context,
                    body: vec![
                        field("Now", vec![now], false, false),
                        field("New", typing(&dots(text), Tone::Plain), true, false),
                        Vec::new(),
                        note(replaces, LABEL),
                    ],
                    go: go("enter", "save"),
                    back: cancel,
                    danger: false,
                }
            }
            Prompt::Rename(old) => Panel {
                title: format!("Rename {old}"),
                context: vec![tag(screen, old)],
                body: vec![
                    field("From", dim(old.as_str()), false, false),
                    field("To", typing(text, Tone::Selected), true, false),
                    Vec::new(),
                    note("Projects that use it follow.", LABEL),
                ],
                go: go("enter", "rename"),
                back: cancel,
                danger: false,
            },
            Prompt::RenameProfileKey(place, old) => Panel {
                title: format!("Rename {old}"),
                context: chip(place.profile.as_str()),
                body: vec![
                    field("From", dim(old.as_str()), false, false),
                    field("To", typing(text, Tone::Selected), true, false),
                    Vec::new(),
                    note(format!("Renames it in {} only.", place.profile), LABEL),
                ],
                go: go("enter", "rename"),
                back: cancel,
                danger: false,
            },
            Prompt::RenameProfile(place) => Panel {
                title: format!("Rename {}", place.profile),
                context: dim(place.project.name()),
                body: vec![
                    field("From", chip(place.profile.as_str()), false, false),
                    field("To", typing(text, Tone::Selected), true, false),
                    Vec::new(),
                    note("Its values move with it.", LABEL),
                ],
                go: go("enter", "rename"),
                back: cancel,
                danger: false,
            },
            Prompt::Backup { first } => {
                let again = first.is_some();
                let typed = typing(&dots(text), Tone::Plain);
                let (passphrase, second) = if again {
                    (dim(dots(first.as_ref().map_or("", |f| f.exposed()))), typed)
                } else {
                    (typed, dim("then once more"))
                };
                let warning = match &screen.message {
                    Some((problem, true)) => vec![
                        span(" ".repeat(3 + LABEL), Tone::Plain),
                        span(problem.clone(), Tone::Error),
                    ],
                    _ if again => note("The same passphrase once more.", LABEL),
                    _ => note(format!("{MIN_PASSPHRASE} characters or more."), LABEL),
                };
                Panel {
                    title: "Back up every key".into(),
                    context: dim("encrypted"),
                    body: vec![
                        field("Passphrase", passphrase, !again, false),
                        field("Again", second, again, false),
                        warning,
                        Vec::new(),
                        note(
                            "Saves every key and profile value in one file in Downloads.",
                            0,
                        ),
                        note(
                            "Without the passphrase nobody can open it, Keynook included.",
                            0,
                        ),
                    ],
                    go: go("enter", if again { "save" } else { "next" }),
                    back: cancel,
                    danger: false,
                }
            }
            Prompt::NewProfile(project) => {
                let has = profiles_of(screen, project);
                Panel {
                    title: "New profile".into(),
                    context: dim(project.name()),
                    body: vec![
                        field("Name", typing(text, Tone::Selected), true, false),
                        Vec::new(),
                        field(
                            "Has",
                            if has.is_empty() {
                                dim("no profiles yet")
                            } else {
                                chips(has.iter().copied(), None)
                            },
                            false,
                            false,
                        ),
                        note("dev, qa, prod or any name.", LABEL),
                    ],
                    go: go("enter", "make"),
                    back: cancel,
                    danger: false,
                }
            }
        },
        Mode::ConfirmDelete(name, None) => Panel {
            title: format!("Delete {name}"),
            context: vec![tag(screen, name)],
            body: vec![
                listed(
                    name.as_str(),
                    own_value(screen, name, 22),
                    vec![span("delete", Tone::Error)],
                    true,
                ),
                Vec::new(),
                note("Its value can't be recovered.", 0),
            ],
            go: go("y", "delete"),
            back: keep,
            danger: true,
        },
        Mode::ConfirmDelete(name, Some(place)) => Panel {
            title: format!("Delete {name}"),
            context: chip(place.profile.as_str()),
            body: vec![
                listed(
                    name.as_str(),
                    profile_value(screen, place, name, 22),
                    vec![span("delete", Tone::Error)],
                    true,
                ),
                Vec::new(),
                note("Its value there can't be recovered. Your own key stays.", 0),
            ],
            go: go("y", "delete"),
            back: keep,
            danger: true,
        },
        Mode::ConfirmShare { name, share } => {
            let flip = if *share {
                vec![
                    span("private", Tone::Dim),
                    span(" → ", Tone::Dim),
                    span("shared", Tone::Accent),
                ]
            } else {
                vec![
                    span("shared", Tone::Accent),
                    span(" → ", Tone::Dim),
                    span("private", Tone::Plain),
                ]
            };
            Panel {
                title: if *share {
                    format!("Share {name}")
                } else {
                    format!("Stop sharing {name}")
                },
                context: dim("your keys"),
                body: vec![
                    listed(name.as_str(), own_value(screen, name, 22), flip, false),
                    Vec::new(),
                    note(
                        if *share {
                            "Every new terminal and app you open gets it, coding agents included."
                        } else {
                            "New terminals and apps won't get it."
                        },
                        0,
                    ),
                ],
                go: go("y", if *share { "share" } else { "stop sharing" }),
                back: cancel,
                danger: false,
            }
        }
        Mode::ConfirmRemoveProfile(place, keys) => {
            let count = match keys {
                1 => "1 value".to_owned(),
                n => format!("{n} values"),
            };
            Panel {
                title: format!("Delete {}", place.profile),
                context: dim(place.project.name()),
                body: vec![
                    listed(
                        place.profile.as_str(),
                        span(pad(&count, 22), Tone::Dim),
                        Vec::new(),
                        true,
                    ),
                    Vec::new(),
                    note(
                        match keys {
                            0 => "It holds no values. Your own keys stay.".to_owned(),
                            _ => format!("Its {count} can't be recovered. Your own keys stay."),
                        },
                        0,
                    ),
                ],
                go: go("y", "delete"),
                back: keep,
                danger: true,
            }
        }
        Mode::ConfirmUninstall => Panel {
            title: "Uninstall Keynook".into(),
            context: Vec::new(),
            body: vec![
                note("Saves an encrypted backup first, then deletes every key", 0),
                note(
                    format!(
                        "and profile value from the {}, the agent skill,",
                        screen.store_name
                    ),
                    0,
                ),
                note("the shell block and Keynook itself.", 0),
            ],
            go: go("y", "uninstall"),
            back: keep,
            danger: true,
        },
        Mode::Update(offer) => {
            let foot: Vec<Line> = offer
                .note
                .iter()
                .flat_map(|text| wrapped(text, WRAP))
                .map(|line| note(line, 0))
                .collect();
            let mut body = release_notes(&offer.notes, 3, room.saturating_sub(foot.len() + 1));
            if !body.is_empty() && !foot.is_empty() {
                body.push(Vec::new());
            }
            body.extend(foot);
            let mut go = Vec::new();
            if offer.can_update {
                go.push(("u", "update".to_owned()));
            }
            go.push(("n", "all notes".to_owned()));
            go.push(("s", "skip it".to_owned()));
            Panel {
                title: format!("Keynook {} is out", offer.version),
                context: dim(format!("you have {}", offer.current)),
                body,
                go,
                back: vec![("l", "later")],
                danger: false,
            }
        }
        Mode::Updating(offer, progress) => {
            let (percent, says) = match progress {
                Progress::Downloading(Some(percent)) => (
                    *percent,
                    format!("Downloading, {percent}%. Keynook then opens again."),
                ),
                Progress::Downloading(None) => {
                    (0, "Downloading. Keynook then opens again.".to_owned())
                }
                _ => (100, "Installing. Keynook then opens again.".to_owned()),
            };
            let done = WRAP * usize::from(percent.min(100)) / 100;
            Panel {
                title: "Updating Keynook".into(),
                context: dim(format!("{} → {}", offer.current, offer.version)),
                body: vec![
                    vec![
                        span("   ", Tone::Plain),
                        span("━".repeat(done), Tone::Accent),
                        span("─".repeat(WRAP - done), Tone::Dim),
                    ],
                    Vec::new(),
                    note(says, 0),
                ],
                go: Vec::new(),
                back: if matches!(progress, Progress::Downloading(_)) {
                    vec![("esc", "cancel")]
                } else {
                    Vec::new()
                },
                danger: false,
            }
        }
        Mode::News(news) => Panel {
            title: format!("What's new in Keynook {}", news.version),
            context: dim(format!("you had {}", news.from)),
            body: release_notes(&news.notes, 6, room),
            go: vec![("n", "all notes".to_owned())],
            back: vec![("enter", "continue")],
            danger: false,
        },
        Mode::Help => Panel {
            title: "Keys".into(),
            context: Vec::new(),
            body: HELP
                .iter()
                .map(|(key, does)| {
                    vec![
                        span("   ", Tone::Plain),
                        span(pad(key, 14), Tone::Accent),
                        span(*does, Tone::Dim),
                    ]
                })
                .collect(),
            go: Vec::new(),
            back: vec![("esc", "close")],
            danger: false,
        },
        Mode::Welcome { selected } => Panel {
            title: "Welcome to Keynook".into(),
            context: Vec::new(),
            body: welcome(screen, *selected),
            go: vec![("↑ ↓", "move".to_owned()), ("enter", "choose".to_owned())],
            back: vec![("esc", "close")],
            danger: false,
        },
        Mode::Browse | Mode::Search => return None,
    })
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
    let mut lines = vec![
        note(format!("Your keys stay in your {}.", screen.store_name), 0),
        note("New terminals and apps get each key you add, unless", 0),
        note("you make it private. To run a project with its keys:", 0),
        Vec::new(),
        vec![span("     keynook run -- npm run dev", Tone::Plain)],
        Vec::new(),
    ];
    for (index, (label, after)) in choices.into_iter().enumerate() {
        let chosen = index == selected;
        let mut line = vec![
            span(if chosen { " ▌ " } else { "   " }, Tone::Accent),
            span(
                pad(label, 24),
                if chosen { Tone::Selected } else { Tone::Plain },
            ),
        ];
        line.extend(after);
        lines.push(line);
    }
    lines
}

/// The panel's lines, framed, `inner` columns wide inside.
fn framed(panel: Panel, inner: usize) -> Vec<Line> {
    let edge = |text: String| span(text, Tone::Dim);
    let row = |content: Line| {
        let content = fit(content, inner);
        let used = width_of(&content);
        let mut line = vec![edge("│".into())];
        line.extend(content);
        line.push(span(" ".repeat(inner.saturating_sub(used)), Tone::Plain));
        line.push(edge("│".into()));
        line
    };
    let title = span(
        panel.title,
        if panel.danger {
            Tone::Danger
        } else {
            Tone::Selected
        },
    );
    let mut context = panel.context;
    context.push(span("  ", Tone::Plain));
    let head = spread(inner, vec![span("  ", Tone::Plain), title], context);
    let mut go = vec![span("  ", Tone::Plain)];
    for (index, (key, label)) in panel.go.iter().enumerate() {
        if index > 0 {
            go.push(span("  ", Tone::Plain));
        }
        // What goes ahead stands out: red when it deletes, else the accent.
        let tone = match (index, panel.danger) {
            (0, true) => Tone::Error,
            (0, false) => Tone::Accent,
            _ => Tone::Plain,
        };
        go.push(span(*key, tone));
        go.push(span(format!(" {label}"), Tone::Dim));
    }
    let mut back = Vec::new();
    for (key, label) in &panel.back {
        back.push(span(*key, Tone::Plain));
        back.push(span(format!(" {label}"), Tone::Dim));
    }
    back.push(span("  ", Tone::Plain));
    let mut lines = vec![vec![edge(format!("╭{}╮", "─".repeat(inner)))]];
    lines.push(row(Vec::new()));
    lines.push(row(head));
    lines.push(row(Vec::new()));
    for line in panel.body {
        lines.push(row(line));
    }
    lines.push(row(Vec::new()));
    lines.push(row(vec![span(
        format!("  {}", "─".repeat(inner.saturating_sub(4))),
        Tone::Dim,
    )]));
    lines.push(row(spread(inner, go, back)));
    lines.push(vec![edge(format!("╰{}╯", "─".repeat(inner)))]);
    lines
}

/// Puts `insert` over `line` from column `left`, keeping what lies on either side.
fn splice(line: &Line, left: usize, insert: &Line) -> Line {
    let mut cells: Vec<(char, Tone)> = line
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.tone)))
        .collect();
    let new: Vec<(char, Tone)> = insert
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.tone)))
        .collect();
    if cells.len() < left + new.len() {
        cells.resize(left + new.len(), (' ', Tone::Plain));
    }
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
    let inner = width
        .saturating_sub(12)
        .clamp(58, 76)
        .min(width.saturating_sub(2));
    let boxed = framed(panel, inner);
    let outer = inner + 2;
    let top = (lines.len().saturating_sub(boxed.len()) / 2)
        .saturating_sub(1)
        .max(1);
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
