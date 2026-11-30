use std::ops::Range;

use keynook_core::KeyName;
use keynook_core::KeyScope;
use keynook_core::doctor::{DoctorCheck, Level};
use keynook_core::preferences::Accent;
use keynook_core::project::Profile;

use crate::key::Key;
use crate::list_items::{ListItem, ProfileReach, ProfileSource, list_items};
use crate::panel::{Click, Drawn, Frame, Panel, Pointer, Target};
use crate::rows::{scope_label, scope_meaning, scope_symbol};
use crate::screen::{KeyAction, KeynookScreen, Mode, ProfilePart, Tone, count_keys};
use crate::settings::{SettingsRow, SettingsState, SetupPart, StarterPart, UninstallPart};
use crate::style::{Line, Span, Style, capitalized_first, fit, wrap};

type Marks = Vec<(Range<usize>, Click)>;

/// A name change a profile switch makes: the name, and the suffix of the key that fills it
/// before and after ("itself" for the name's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileChange {
    pub name: KeyName,
    pub from: String,
    pub to: String,
}

fn strip(line: Line, marks: Marks) -> Drawn {
    Drawn {
        lines: vec![line],
        targets: marks
            .into_iter()
            .map(|(columns, click)| Target {
                row: 0,
                columns,
                click,
            })
            .collect(),
        caret: None,
    }
}

fn hint_line(error: Option<&str>, hint: &str) -> Line {
    match error {
        Some(error) => Line::text(format!("× {error}"), Style::BAD),
        None => Line::text(hint, Style::QUIET),
    }
}

fn secondary(focused: bool) -> Style {
    if focused {
        Style::FOCUSED | Style::STRONG
    } else {
        Style::CHIP
    }
}

fn primary(focused: bool) -> Style {
    if focused {
        Style::ACCENT | Style::FOCUSED | Style::STRONG
    } else {
        Style::CHIP | Style::ACCENT | Style::STRONG
    }
}

fn danger(focused: bool) -> Style {
    if focused {
        Style::BAD | Style::FOCUSED | Style::STRONG
    } else {
        Style::CHIP | Style::BAD | Style::STRONG
    }
}

fn chip_style(profile: &Profile) -> Style {
    if *profile == Profile::prod() {
        Style::CHIP | Style::WARN | Style::STRONG
    } else {
        Style::CHIP | Style::STRONG
    }
}

fn dropping_first(text: &str) -> String {
    text.chars().skip(1).collect()
}

/// Drawing: a header line, the keys panel with the detail panel beside it on a wide screen, or
/// the settings page, the hints along the bottom, then any dialog over the dimmed screen and a
/// notice in the corner.
impl KeynookScreen {
    /// Rows for keys in a window `height` lines tall: what the header, the hints, the panel's
    /// border, the search box, the gap under it and the column heads leave, and the status line
    /// under the keys when the detail panel is off.
    pub fn list_height(height: usize, with_status: bool) -> usize {
        let tall = Self::is_tall(height);
        let used = 6 + usize::from(tall) + usize::from(with_status && tall);
        height.saturating_sub(used).max(1)
    }

    /// A window tall enough for the gap under the search box and the status line; a shorter
    /// one gives them up to keep keys in view.
    pub fn is_tall(height: usize) -> bool {
        height >= 12
    }

    /// The detail panel sits beside the keys in a window this wide or wider, unless values show.
    pub const DETAIL_WIDTH: usize = 96;

    pub fn shows_detail(&self, width: usize) -> bool {
        width >= Self::DETAIL_WIDTH
            && self.shown_values.is_none()
            && !self.rows.is_empty()
            && self.load_error.is_none()
    }

    /// Settings take the panels' place, and stay behind the dialogs they open.
    pub fn shows_settings_page(&self) -> bool {
        match &self.mode {
            Mode::Settings(..) | Mode::Uninstall(_) => true,
            Mode::ExportFile(_, from_uninstall) => *from_uninstall,
            Mode::Update { from_settings, .. } => *from_settings,
            _ => false,
        }
    }

    fn store(&self) -> &str {
        &self.services.store_name
    }

    /// The lines of a frame, for tests and callers that don't click.
    pub fn lines(&self, width: usize, height: usize) -> Vec<Line> {
        self.frame(width, height).lines
    }

    /// Exactly `height` lines, none wider than `width`, with the clickable parts marked.
    pub fn frame(&self, width: usize, height: usize) -> Frame {
        let mut frame = Frame::default();
        let rows = height.max(8);
        frame.lines = vec![Line::new(); rows];
        let (header, marks) = self.header_line(width);
        frame.overlay(strip(header, marks), 0, 0);
        let page = if self.shows_settings_page() {
            self.settings_page(width, rows - 2)
        } else {
            None
        };
        if let Some(page) = page {
            frame.overlay(page.drawn(Some(rows - 2)), 1, 0);
        } else {
            let detail = self.shows_detail(width);
            let list_width = if detail { width * 62 / 100 } else { width };
            frame.overlay(
                self.list_panel(list_width, rows - 2, !detail)
                    .drawn(Some(rows - 2)),
                1,
                0,
            );
            if detail && let Some(panel) = self.detail_panel(width - list_width) {
                frame.overlay(panel.drawn(Some(rows - 2)), 1, list_width);
            }
        }
        let (hints, hint_marks) = self.footer(width);
        frame.overlay(strip(hints.clone(), hint_marks.clone()), rows - 1, 0);
        if self.is_dialog_open() {
            // Behind a dialog everything fades but the hints, which still work.
            frame.lines = frame.lines.iter().map(Line::dimmed).collect();
            frame.targets.clear();
            frame.caret = None;
            frame.lines[rows - 1] = Line::new();
            frame.overlay(strip(hints, hint_marks), rows - 1, 0);
        }
        if let Some((panel, top, left)) = self.dialog_panel(width, rows) {
            let drawn = panel.drawn(None);
            let tall = drawn.lines.len();
            let top = top.unwrap_or_else(|| ((rows - 1).saturating_sub(tall) / 2).max(1));
            let left = left.unwrap_or_else(|| width.saturating_sub(panel.width) / 2);
            frame.targets.push(Target {
                row: -1,
                columns: 0..0,
                click: Click::Nothing,
            });
            for row in 0..tall {
                frame.targets.push(Target {
                    row: (top + row) as isize,
                    columns: left..(left + panel.width),
                    click: Click::Inside,
                });
            }
            frame.overlay(drawn, top, left);
            // A shadow one row down and two columns right.
            let bottom = top + tall;
            for (row, line) in frame
                .lines
                .iter_mut()
                .enumerate()
                .take(rows - 1)
                .skip(top + 1)
            {
                if row > bottom {
                    break;
                }
                let columns = if row == bottom {
                    (left + 2)..(left + panel.width + 2)
                } else {
                    (left + panel.width)..(left + panel.width + 2)
                };
                *line = line.adding(Style::SHADOW, columns);
            }
        }
        if let Some(toast) = self.toast_lines(width) {
            let top = (rows - 2).saturating_sub(toast.len()).max(1);
            let left = width.saturating_sub(toast.first().map_or(0, Line::width) + 2);
            frame.overlay(
                Drawn {
                    lines: toast,
                    targets: Vec::new(),
                    caret: None,
                },
                top,
                left,
            );
        }
        frame.lines.truncate(height);
        frame.lines = frame.lines.iter().map(|l| l.truncated(width)).collect();
        frame
            .targets
            .retain(|t| t.row >= 0 && (t.row as usize) < height);
        self.show_hover(&mut frame);
        frame.caret = frame.caret.filter(|c| c.row < height && c.column < width);
        frame
    }

    /// Marks what the pointer is over, if a click there does something, and picks the pointer's
    /// shape: a hand over things that act, a text cursor over the search box.
    fn show_hover(&self, frame: &mut Frame) {
        let Some((row, column)) = self.pointer else {
            return;
        };
        let Some(target) = frame
            .targets
            .iter()
            .rev()
            .find(|t| t.row == row as isize && t.columns.contains(&column))
            .cloned()
        else {
            return;
        };
        match target.click {
            Click::Nothing | Click::Inside => return,
            Click::Row(_) if self.is_dialog_open() => return,
            Click::Search => frame.pointer = Pointer::Text,
            _ => frame.pointer = Pointer::Pointer,
        }
        // The selected row already stands out; it only takes the hand.
        if let Click::Row(index) = target.click
            && index == self.cursor
        {
            return;
        }
        let row = target.row as usize;
        frame.lines[row] = frame.lines[row].adding(Style::HOVERED, target.columns);
    }

    // MARK: - Header and hints

    /// The app's name, the profile on, where it was chosen and the project; on the right, what
    /// to keep in mind (values on screen, a newer version) and the version. Prod tints the line.
    pub fn header_line(&self, width: usize) -> (Line, Marks) {
        let prod = self.profile_view.profile.as_ref() == Some(&Profile::prod());
        let mut line = Line::text(" ", Style::NONE);
        let mut marks: Marks = Vec::new();
        line.add("keynook", Style::STRONG);
        if self.rows.is_empty() && self.load_error.is_none() {
            line.add(
                format!("  API keys in your {}, by name", self.store()),
                Style::QUIET,
            );
        } else {
            if let Some(profile) = &self.profile_view.profile {
                line.add("  ", Style::NONE);
                let start = line.width();
                let shown = if prod { "PROD" } else { profile.name() };
                line.add(
                    format!(" ◆ {shown} "),
                    if prod {
                        Style::BAD | Style::FOCUSED | Style::STRONG
                    } else {
                        Style::CHIP | Style::ACCENT | Style::STRONG
                    },
                );
                marks.push((start..line.width(), Click::Key(Key::Character('P'))));
                line.add(
                    format!(" {}", self.profile_view.source_words()),
                    if prod { Style::BAD } else { Style::QUIET },
                );
            }
            if let Some(project) = &self.profile_view.project {
                line.add("  in ", Style::QUIET);
                line.add(project.clone(), Style::NONE);
            }
        }
        let mut right = Line::new();
        let mut right_marks: Marks = Vec::new();
        if self.shown_values.is_some() {
            right.add(" values shown ", Style::CHIP | Style::WARN | Style::STRONG);
            right.add("  ", Style::NONE);
        }
        if let Some(newer) = &self.newer_version {
            let start = right.width();
            right.add(
                format!(" ↑ {newer} "),
                Style::CHIP | Style::WARN | Style::STRONG,
            );
            right_marks.push((start..right.width(), Click::Key(Key::Character('U'))));
            right.add("  ", Style::NONE);
        }
        if let Some(version) = &self.version {
            right.add(format!("v{version}"), Style::QUIET);
        }
        right.add(" ", Style::NONE);
        let offset = (line.width() + 2).max(width.saturating_sub(right.width()));
        line.pad(offset);
        line.spans.extend(right.spans);
        marks.extend(
            right_marks
                .into_iter()
                .map(|(c, click)| ((c.start + offset)..(c.end + offset), click)),
        );
        line.pad(width);
        if prod {
            line = Line::from_spans(
                line.spans
                    .into_iter()
                    .map(|s| Span {
                        style: if s.style.contains(Style::FOCUSED) {
                            s.style
                        } else {
                            s.style | Style::PROD_BAR
                        },
                        text: s.text,
                    })
                    .collect(),
            );
        }
        (line, marks)
    }

    /// The keys that work now, with the hints people need least dropped first in a narrow
    /// window; in the list, commands, help and quit stay at the right end.
    pub fn footer(&self, width: usize) -> (Line, Marks) {
        type Hint = (&'static str, &'static str, Option<Key>);
        let mut pinned: Vec<Hint> = Vec::new();
        let close: Hint = ("esc", "close", Some(Key::Escape));
        let cancel: Hint = ("esc", "cancel", Some(Key::Escape));
        let ch = |c: char| Some(Key::Character(c));
        let mut hints: Vec<Hint> = match &self.mode {
            Mode::Browse => {
                let hints = if self.rows.is_empty() && self.load_error.is_none() {
                    vec![
                        ("↑ ↓", "choose", None),
                        ("⏎", "start", Some(Key::Enter)),
                        ("a", "add", ch('a')),
                        ("i", "import", ch('i')),
                        (",", "settings", ch(',')),
                    ]
                } else {
                    let mut hints = vec![
                        ("⏎", "copy", Some(Key::Enter)),
                        ("/", "search", ch('/')),
                        ("space", "actions", ch(' ')),
                        (
                            "tab",
                            if self.shown_values.is_none() {
                                "show values"
                            } else {
                                "hide values"
                            },
                            Some(Key::Tab),
                        ),
                        ("P", "profile", ch('P')),
                        ("a", "add", ch('a')),
                        ("e", "edit", ch('e')),
                        ("s", "where", ch('s')),
                        ("r", "rename", ch('r')),
                        ("d", "delete", ch('d')),
                        (",", "settings", ch(',')),
                    ];
                    if self.selected_item().and_then(|i| i.base()).is_some() {
                        hints.push(("← →", "fold", None));
                    }
                    pinned = vec![("⌃K", "commands", Some(Key::Control('k')))];
                    hints
                };
                pinned.extend([("?", "help", ch('?')), ("q", "quit", ch('q'))]);
                hints
            }
            Mode::Search => vec![
                ("↑ ↓", "move", None),
                ("⏎", "done", Some(Key::Enter)),
                ("esc", "clear", Some(Key::Escape)),
            ],
            Mode::Add(form) => {
                use crate::screen::AddPart;
                match form.focus {
                    AddPart::Name | AddPart::Value => vec![
                        ("⏎", "next", Some(Key::Enter)),
                        ("tab", "next field", Some(Key::Tab)),
                        ("⌃S", "add", Some(Key::Control('s'))),
                        cancel,
                    ],
                    AddPart::Scope | AddPart::Profile => vec![
                        ("← →", "choose", None),
                        ("⏎", "next", Some(Key::Enter)),
                        ("⌃S", "add", Some(Key::Control('s'))),
                        cancel,
                    ],
                    AddPart::Cancel | AddPart::Add => vec![
                        ("← →", "move", None),
                        ("⏎", "press", Some(Key::Enter)),
                        cancel,
                    ],
                }
            }
            Mode::Rename(..) => vec![("⏎", "rename", Some(Key::Enter)), cancel],
            Mode::NewValue(..) => vec![("⏎", "save", Some(Key::Enter)), cancel],
            Mode::ImportFile(_) => vec![
                ("tab", "complete", Some(Key::Tab)),
                ("⏎", "import", Some(Key::Enter)),
                cancel,
            ],
            Mode::Scope(..) => vec![
                ("↑ ↓", "choose", None),
                ("1 2 3", "pick", None),
                ("⏎", "save", Some(Key::Enter)),
                cancel,
            ],
            Mode::Delete(..) => vec![
                ("← →", "choose", None),
                ("y", "delete", ch('y')),
                ("esc", "keep", Some(Key::Escape)),
            ],
            Mode::Settings(state, row) => match row {
                SettingsRow::Uninstall => vec![
                    ("↑ ↓", "move", None),
                    ("⏎", "uninstall…", Some(Key::Enter)),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
                SettingsRow::CheckUpdates => vec![
                    ("↑ ↓", "move", None),
                    (
                        "⏎",
                        if state.newer_version.is_none() {
                            "check"
                        } else {
                            "update…"
                        },
                        Some(Key::Enter),
                    ),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
                _ => vec![
                    ("↑ ↓", "move", None),
                    ("← →", "change", None),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
            },
            Mode::Setup { focus, .. } => {
                if matches!(focus, SetupPart::Terminals | SetupPart::Apps) {
                    vec![
                        ("↑ ↓", "move", None),
                        ("space", "tick", ch(' ')),
                        ("y", "set up", ch('y')),
                    ]
                } else {
                    vec![
                        ("← →", "move", None),
                        ("⏎", "press", Some(Key::Enter)),
                        ("esc", "not now", Some(Key::Escape)),
                    ]
                }
            }
            Mode::Uninstall(_) => vec![
                ("← →", "move", None),
                ("⏎", "press", Some(Key::Enter)),
                ("esc", "keep", Some(Key::Escape)),
            ],
            Mode::Update { .. } => vec![
                ("← →", "move", None),
                ("⏎", "press", Some(Key::Enter)),
                ("esc", "later", Some(Key::Escape)),
            ],
            Mode::Actions(..) | Mode::Palette(..) => vec![
                ("↑ ↓", "move", None),
                ("⏎", "choose", Some(Key::Enter)),
                close,
            ],
            Mode::Profile(_) => vec![
                ("tab", "next", Some(Key::Tab)),
                ("← →", "choose", None),
                ("⏎", "switch", Some(Key::Enter)),
                cancel,
            ],
            Mode::ExportFile(..) => vec![("⏎", "export", Some(Key::Enter)), cancel],
            Mode::Checks(_) | Mode::Help => vec![close],
        };
        fn measure(hints: &[Hint]) -> usize {
            if hints.is_empty() {
                return 0;
            }
            hints
                .iter()
                .map(|(k, a, _)| k.chars().count() + 1 + a.chars().count())
                .sum::<usize>()
                + 3 * (hints.len() - 1)
        }
        let pinned_width = if pinned.is_empty() {
            0
        } else {
            measure(&pinned) + 4
        };
        for dropped in [
            "fold",
            "rename",
            "edit",
            "add",
            "settings",
            "where",
            "delete",
            "profile",
            "actions",
            "show values",
            "hide values",
            "search",
            "next field",
        ] {
            if 1 + measure(&hints) + pinned_width > width {
                hints.retain(|(_, action, _)| *action != dropped);
            }
        }
        let mut line = Line::text(" ", Style::NONE);
        let mut marks: Marks = Vec::new();
        let mut put = |line: &mut Line, hints: &[Hint]| {
            for (index, (key, action, press)) in hints.iter().enumerate() {
                if index > 0 {
                    line.add("   ", Style::NONE);
                }
                let start = line.width();
                line.add(*key, Style::STRONG);
                line.add(format!(" {action}"), Style::QUIET);
                if let Some(press) = press {
                    marks.push((start..line.width(), Click::Key(press.clone())));
                }
            }
        };
        put(&mut line, &hints);
        if !pinned.is_empty() {
            let column = (line.width() + 4).max(width.saturating_sub(measure(&pinned) + 1));
            line.pad(column);
            put(&mut line, &pinned);
        }
        (line, marks)
    }

    // MARK: - Keys and detail

    /// The keys panel: the search box, then the keys, with NAME_DEV and NAME_PROD under NAME.
    fn list_panel(&self, width: usize, height: usize, with_status: bool) -> Panel {
        let mut panel = Panel::new("Keys", Style::ACCENT, width);
        panel.title_style = Style::ACCENT | Style::STRONG;
        let items = self.visible_items();
        let inner = panel.inner();
        let matched = items.iter().filter(|i| i.row().is_some()).count();
        panel.corner = Some(Line::text(
            if self.filter.is_empty() {
                count_keys(self.rows.len())
            } else {
                format!("{matched} of {}", count_keys(self.rows.len()))
            },
            Style::QUIET,
        ));

        // The search box, right above the list it filters.
        let mut search = Line::new();
        if self.mode == Mode::Search {
            search.add("/ ", Style::ACCENT);
            let (shown, caret) = self.filter.visible(inner.saturating_sub(20));
            search.add(shown, Style::NONE);
            panel.set_caret(2 + caret, true);
        } else if !self.filter.is_empty() {
            search.add("/ ", Style::ACCENT);
            search.add(self.filter.text(), Style::NONE);
            search.pad(inner.saturating_sub(17));
            search.add("esc clears", Style::QUIET);
        } else {
            search.add("/ ", Style::QUIET);
            search.add("Search keys", Style::QUIET);
        }
        panel.add(search, Some(Click::Search), false);
        let tall = Self::is_tall(height + 2);
        if tall {
            panel.push(Line::new());
        }

        if let Some(error) = &self.load_error {
            panel.push(Line::text("Couldn't read your keys.", Style::BAD));
            panel.push(Line::text(error.clone(), Style::QUIET));
            panel.push(Line::new());
            panel.push(Line::text("Press c to run the checks.", Style::QUIET));
            return panel;
        }
        if self.rows.is_empty() {
            self.add_starter(&mut panel);
            return panel;
        }
        let show_value = inner >= 44;
        let goes_width = 17;
        let longest_value = self
            .shown_values
            .as_ref()
            .and_then(|v| v.values().map(|v| v.exposed().chars().count()).max())
            .unwrap_or(0);
        let value_width = if !show_value {
            0
        } else if self.shown_values.is_none() {
            11
        } else {
            14.max((longest_value + 2).min(inner.saturating_sub(22) / 2))
        };
        let longest = items
            .iter()
            .map(|i| i.name().as_str().chars().count())
            .max()
            .unwrap_or(0);
        let name_width =
            8.max((longest + 1).min(inner.saturating_sub(2 + value_width + goes_width + 1)));
        let value_column = 2 + name_width + 1;
        let goes_column = value_column + value_width;
        let mut header = Line::text("  ", Style::NONE);
        header.add("Name", Style::QUIET);
        header.pad(value_column);
        if show_value {
            header.add("Value", Style::QUIET);
            header.pad(goes_column);
        }
        header.add("Goes to", Style::QUIET);
        panel.push(header);

        if items.is_empty() {
            panel.push(Line::new());
            panel.push(Line::text(
                format!("  Nothing matches “{}”.", self.filter.text()),
                Style::QUIET,
            ));
            return panel;
        }
        let room = Self::list_height(height + 2, with_status);
        let profiles = self.grouping_profiles();
        for (index, item) in items.iter().enumerate().skip(self.scroll).take(room) {
            let is_selected = index == self.cursor;
            let mut line = Line::new();
            line.add(
                if is_selected && self.draws_surfaces {
                    "▎"
                } else {
                    " "
                },
                Style::ACCENT,
            );
            let mut name_spans = 0..0;
            match item {
                ListItem::Key { row, has_profiles } => {
                    let fold = if *has_profiles {
                        if self.folded.contains(&row.name) {
                            "▸"
                        } else {
                            "▾"
                        }
                    } else {
                        " "
                    };
                    line.add(fold, Style::QUIET);
                    let start = line.spans.len();
                    line.spans.extend(
                        self.highlighted(&fit(row.name.as_str(), name_width - 1))
                            .spans,
                    );
                    name_spans = start..line.spans.len();
                }
                ListItem::Group(name) => {
                    line.add(
                        if self.folded.contains(name) {
                            "▸"
                        } else {
                            "▾"
                        },
                        Style::QUIET,
                    );
                    let start = line.spans.len();
                    line.spans
                        .extend(self.highlighted(&fit(name.as_str(), name_width - 1)).spans);
                    name_spans = start..line.spans.len();
                }
                ListItem::Variant { profile, last, .. } => {
                    line.add(" ", Style::NONE);
                    line.add(if *last { "└─ " } else { "├─ " }, Style::LINE);
                    line.add(format!(" {} ", profile.name()), chip_style(profile));
                    line.add(format!(" {}", profile.suffix()), Style::QUIET);
                }
            }
            line.pad(value_column);
            if show_value {
                if let ListItem::Group(name) = item {
                    let count = self
                        .rows
                        .iter()
                        .filter(|r| {
                            profiles
                                .iter()
                                .any(|p| p.base(&r.name).as_ref() == Some(name))
                        })
                        .count();
                    line.add(format!("{count} profiles"), Style::QUIET);
                } else if let Some(row) = item.row() {
                    if let Some(value) = self.shown_values.as_ref().and_then(|v| v.get(&row.name)) {
                        line.add(
                            fit(&printable(value.exposed()), value_width - 2),
                            Style::STRONG,
                        );
                    } else if row.length.is_some() {
                        // Dots for the hidden part, then the last four characters of a long value.
                        line.add("••••", Style::LINE);
                        if let Some(ending) = &row.ending {
                            line.add(dropping_first(ending), Style::QUIET);
                        }
                    } else {
                        line.add("—", Style::QUIET);
                    }
                }
                line.pad(goes_column);
            }
            let in_use = matches!(item, ListItem::Variant { profile, .. }
                if item.base().and_then(|b| self.profile_in_use(&b)).as_ref() == Some(profile));
            if in_use {
                line.add("◆ in use", Style::ACCENT);
            } else if let Some(row) = item.row() {
                let (symbol, text, symbol_style, style) = row.status();
                line.add(symbol, symbol_style);
                line.add(format!(" {text}"), style);
            }
            if is_selected {
                line.pad(inner);
                if self.draws_surfaces {
                    // A soft surface across the row, a marker in the accent at its edge and the
                    // name in bold.
                    line = Line::from_spans(
                        line.spans
                            .into_iter()
                            .enumerate()
                            .map(|(offset, span)| {
                                let mut style = span.style | Style::SELECTED;
                                if name_spans.contains(&offset) {
                                    style.insert(Style::STRONG);
                                }
                                Span {
                                    text: span.text,
                                    style,
                                }
                            })
                            .collect(),
                    );
                } else {
                    // A bar across the whole row in reverse, which reads as a bar with no colour.
                    line = Line::from_spans(
                        line.spans
                            .into_iter()
                            .map(|s| Span {
                                style: s.style.intersection(Style::FIELD) | Style::SELECTED,
                                text: s.text,
                            })
                            .collect(),
                    );
                }
                panel.set_caret(0, false);
            }
            panel.add(line, Some(Click::Row(index)), false);
        }
        if items.len() > room {
            let last = (self.scroll + room).min(items.len());
            panel.footnote = Some(Line::text(
                format!("{}–{last} of {}", self.scroll + 1, items.len()),
                Style::QUIET,
            ));
        }
        if with_status && tall {
            panel.pin(self.status_line());
        }
        panel
    }

    /// With no keys, the list says so and offers the ways to bring them in.
    fn add_starter(&self, panel: &mut Panel) {
        panel.push(Line::text("  No keys yet", Style::STRONG));
        panel.push(Line::new());
        let intro = format!(
            "Keynook keeps your API keys in the {} and gives them to your terminals and apps by name. Bring them in:",
            self.store()
        );
        for piece in wrap(&intro, (panel.inner() - 4).min(72)) {
            panel.push(Line::text(format!("  {piece}"), Style::QUIET));
        }
        let room = panel.inner().min(76);
        for (index, part) in self.starter_parts().iter().enumerate() {
            panel.push(Line::new());
            let is_selected = index == self.cursor;
            let surface = if is_selected && self.draws_surfaces {
                Style::SELECTED
            } else {
                Style::NONE
            };
            let mut title = Line::new();
            title.add(
                if is_selected {
                    if self.draws_surfaces { "▎ " } else { "› " }
                } else {
                    "  "
                },
                Style::ACCENT,
            );
            title.add(part.title(), Style::STRONG);
            let key = match part {
                StarterPart::ImportFound(_) => {
                    if is_selected {
                        "⏎"
                    } else {
                        ""
                    }
                }
                StarterPart::AddKey => "a",
                StarterPart::ImportFile => "i",
            };
            title.pad(room - key.chars().count());
            title.add(key, Style::QUIET);
            let mut meaning = Line::text("  ", Style::NONE);
            meaning.add(fit(&part.meaning(), room - 2), Style::QUIET);
            meaning.pad(room);
            panel.add(title.styled(surface), Some(Click::Part(index)), false);
            panel.add(meaning.styled(surface), Some(Click::Part(index)), false);
        }
    }

    /// A key's name with the part that matches the search underlined.
    fn highlighted(&self, name: &str) -> Line {
        let text = self.filter.text();
        if text.is_empty() {
            return Line::plain_text(name);
        }
        let lower = name.to_lowercase();
        let Some(start) = lower.find(&text.to_lowercase()) else {
            return Line::plain_text(name);
        };
        // Key names are ASCII, so lowercase byte offsets are the name's own.
        let end = (start + text.len()).min(name.len());
        if !name.is_char_boundary(start) || !name.is_char_boundary(end) {
            return Line::plain_text(name);
        }
        let mut line = Line::plain_text(&name[..start]);
        line.add(
            &name[start..end],
            Style::FIELD | Style::STRONG | Style::ACCENT,
        );
        line.add(&name[end..], Style::NONE);
        line
    }

    /// Under the keys when the detail panel is off: one sentence about the selected key.
    fn status_line(&self) -> Line {
        let mut line = Line::text("  ", Style::NONE);
        if !self.is_dialog_open() && self.load_error.is_none() {
            if let Some(row) = self.selected() {
                line.add(row.explanation(), Style::QUIET);
            } else if let Some(base) = self.selected_item().and_then(|i| i.base()) {
                line.add(self.fill_sentence(&base), Style::QUIET);
            }
        }
        line
    }

    /// What fills `base` here, in a sentence.
    fn fill_sentence(&self, base: &KeyName) -> String {
        let own = self.rows.iter().any(|r| r.name == *base);
        let Some(profile) = &self.profile_view.profile else {
            return if own {
                format!("No profile is on here, so {base} gets the key itself.")
            } else {
                format!("No profile is on here, so no key fills {base}.")
            };
        };
        if self.profile_in_use(base).as_ref() == Some(profile) {
            let place = match self.profile_view.source {
                Some(ProfileSource::Terminal) => "in this terminal",
                Some(ProfileSource::Folder) => "in this folder",
                Some(ProfileSource::Everywhere) if self.gives_apps() => "everywhere, apps included",
                Some(ProfileSource::Everywhere) => "everywhere",
                Some(ProfileSource::FileDefault) | None => "here",
            };
            return format!("{base} gets the {profile} value {place}.");
        }
        if own {
            format!("No {profile} value, so {base} gets the key itself.")
        } else {
            format!("No {profile} value, so no key fills {base} here.")
        }
    }

    /// Beside the keys on a wide screen: everything about the selected one.
    fn detail_panel(&self, width: usize) -> Option<Panel> {
        let item = self.selected_item()?;
        let mut panel = Panel::new(item.name().as_str(), Style::LINE, width);
        let inner = panel.inner();
        let label = |panel: &mut Panel, text: &str| {
            panel.push(Line::text(text, Style::QUIET | Style::STRONG))
        };
        let paragraph = |panel: &mut Panel, text: &str, style: Style| {
            for piece in wrap(text, inner) {
                panel.push(Line::text(piece, style));
            }
        };
        let profiles = self.grouping_profiles();
        match &item {
            ListItem::Key { row, has_profiles } => {
                let text = if *has_profiles {
                    format!("{} · its profiles below", scope_label(row.scope))
                } else {
                    scope_label(row.scope).to_owned()
                };
                panel.push(Line::text(text, Style::QUIET));
            }
            ListItem::Group(name) => {
                let count = self
                    .rows
                    .iter()
                    .filter(|r| {
                        profiles
                            .iter()
                            .any(|p| p.base(&r.name).as_ref() == Some(name))
                    })
                    .count();
                panel.push(Line::text(
                    format!("{count} profile keys, no key of its own"),
                    Style::QUIET,
                ));
            }
            ListItem::Variant { profile, .. } => {
                let base = item
                    .base()
                    .map(|b| b.as_str().to_owned())
                    .unwrap_or_default();
                panel.push(Line::text(
                    fit(&format!("the {profile} value of {base}"), inner),
                    Style::QUIET,
                ));
            }
        }
        panel.push(Line::new());
        if let Some(row) = item.row() {
            label(&mut panel, "Value");
            if let Some(length) = row.length {
                let mut value = Line::plain_text("•".repeat(8));
                if let Some(ending) = &row.ending {
                    value.add(dropping_first(ending), Style::NONE);
                }
                value.add(format!("  {length} characters"), Style::QUIET);
                panel.push(value);
            } else {
                panel.push(Line::text(
                    format!("No value in the {}.", self.store()),
                    Style::BAD,
                ));
            }
            panel.push(Line::new());
            label(&mut panel, "Goes to");
            let mut scope = Line::new();
            scope.add(
                scope_symbol(row.scope),
                if row.scope == KeyScope::Everywhere {
                    Style::ACCENT
                } else {
                    Style::QUIET
                },
            );
            scope.add(format!(" {}", scope_label(row.scope)), Style::NONE);
            panel.push(scope);
            let meaning = scope_meaning(row.scope, row.name.as_str(), self.gives_apps());
            paragraph(
                &mut panel,
                &format!("{}.", capitalized_first(&meaning)),
                Style::QUIET,
            );
            if row.is_problem() {
                panel.push(Line::new());
                paragraph(&mut panel, &format!("! {}", row.explanation()), Style::WARN);
            }
            panel.push(Line::new());
        }
        if let Some(base) = item.base() {
            label(&mut panel, "Profiles");
            let in_use = self.profile_in_use(&base);
            for profile in &profiles {
                let Some(variant) = profile.variant(&base) else {
                    continue;
                };
                let Some(row) = self.rows.iter().find(|r| r.name == variant) else {
                    continue;
                };
                let mut line = Line::new();
                line.add(
                    if in_use.as_ref() == Some(profile) {
                        "◆ "
                    } else {
                        "  "
                    },
                    Style::ACCENT,
                );
                line.add(format!(" {} ", profile.name()), chip_style(profile));
                line.add(format!(" {}", profile.suffix()), Style::QUIET);
                if let Some(ending) = &row.ending {
                    line.pad(inner - 8);
                    line.add(format!("••••{}", dropping_first(ending)), Style::QUIET);
                }
                panel.push(line);
            }
            if let Some(own) = self.rows.iter().find(|r| r.name == base) {
                let mut line = Line::new();
                let on = in_use.is_none() && self.profile_view.profile.is_some();
                line.add(if on { "◆ " } else { "  " }, Style::ACCENT);
                line.add(" none ", Style::CHIP | Style::STRONG);
                line.add(" the key itself", Style::QUIET);
                if let Some(ending) = &own.ending {
                    line.pad(inner - 8);
                    line.add(format!("••••{}", dropping_first(ending)), Style::QUIET);
                }
                panel.push(line);
            }
            panel.push(Line::new());
            paragraph(&mut panel, &self.fill_sentence(&base), Style::NONE);
            panel.push(Line::new());
        }
        let name = item.base().unwrap_or_else(|| item.name().clone());
        if let Some(project) = &self.profile_view.project
            && (self.profile_view.uses.contains(&name)
                || self.profile_view.uses.contains(item.name()))
        {
            label(&mut panel, "Used by");
            let mut line = Line::plain_text(project.clone());
            line.add("  .keynook", Style::QUIET);
            panel.push(line);
        }
        Some(panel)
    }

    /// A notice in the bottom right corner, over the panels: done, a problem, or news.
    fn toast_lines(&self, width: usize) -> Option<Vec<Line>> {
        let notice = self.notice.as_ref()?;
        if notice.until <= (self.services.now)() {
            return None;
        }
        let (symbol, tone) = match notice.tone {
            Tone::Done => ("✓", Style::GOOD),
            Tone::Problem => ("×", Style::BAD),
            Tone::Info => ("↑", Style::ACCENT),
        };
        let box_width = width
            .saturating_sub(4)
            .min(30.max(notice.text.chars().count() + 8));
        let pieces = wrap(&notice.text, box_width.saturating_sub(6));
        let row = |symbol: &str, text: &str| {
            let mut line = Line::text("▌", tone);
            line.add(" ", Style::NONE);
            line.add(symbol, tone | Style::STRONG);
            line.add(" ", Style::NONE);
            line.add(
                text,
                if symbol.trim().is_empty() {
                    Style::QUIET
                } else {
                    Style::NONE
                },
            );
            line.pad(box_width);
            line.styled(Style::RAISED)
        };
        let mut lines = vec![row(" ", "")];
        for (index, piece) in pieces.iter().enumerate() {
            lines.push(row(if index == 0 { symbol } else { " " }, piece));
        }
        lines.push(row(" ", ""));
        Some(lines)
    }

    // MARK: - Settings

    /// Settings in sections, one line a setting with its choices beside its name and the focused
    /// one explained beside it, or under it in a narrow window. The rows behind a dialog that
    /// settings opened show as they were.
    fn settings_page(&self, width: usize, height: usize) -> Option<Panel> {
        let (state, focused): (SettingsState, SettingsRow) = match &self.mode {
            Mode::Settings(state, row) => (state.clone(), *row),
            Mode::Update { .. } => (
                (self.services.settings.as_ref()?.load)(),
                SettingsRow::CheckUpdates,
            ),
            _ => (
                (self.services.settings.as_ref()?.load)(),
                SettingsRow::Uninstall,
            ),
        };
        let mut panel = Panel::new("Settings", Style::ACCENT, width);
        panel.title_style = Style::ACCENT | Style::STRONG;
        let inner = panel.inner();
        let roomy = height >= 28;
        let column = 25;
        let why_column = column + 35;
        let inline = inner >= why_column + 28;
        let sections: [(&str, &[SettingsRow]); 5] = [
            (
                "Where keys go",
                &[SettingsRow::Terminals, SettingsRow::OpenAtLogin],
            ),
            ("Profiles", &[SettingsRow::Profile]),
            ("Clipboard", &[SettingsRow::Clipboard]),
            ("Look", &[SettingsRow::Accent]),
            (
                "Updates",
                &[SettingsRow::AutomaticUpdates, SettingsRow::CheckUpdates],
            ),
        ];
        // The focused setting's explanation runs down beside the rows from its own; in a narrow
        // window it goes under the row instead.
        let mut beside: Vec<String> = Vec::new();
        let add = |panel: &mut Panel, beside: &mut Vec<String>, mut line: Line| {
            if inline && !beside.is_empty() {
                line.pad(why_column);
                line.add(beside.remove(0), Style::QUIET);
            }
            panel.push(line);
        };
        for (number, (title, rows)) in sections.iter().enumerate() {
            if number > 0 && roomy {
                add(&mut panel, &mut beside, Line::new());
            }
            add(
                &mut panel,
                &mut beside,
                Line::text(*title, Style::QUIET | Style::STRONG),
            );
            for &row in rows.iter() {
                let is_focused = row == focused;
                let mut line = Line::new();
                line.add(if is_focused { "▎ " } else { "  " }, Style::ACCENT);
                let title = if row == SettingsRow::CheckUpdates {
                    "Version"
                } else {
                    row.title(&state)
                };
                line.add(
                    title,
                    if is_focused {
                        Style::ACCENT | Style::STRONG
                    } else {
                        Style::NONE
                    },
                );
                line.pad(column);
                panel.mark(0..column, Click::Part(row.index()));
                if row == SettingsRow::CheckUpdates {
                    line.add(state.version.clone(), Style::STRONG);
                    match &state.newer_version {
                        Some(newer) => line.add(format!("  {newer} is out"), Style::ACCENT),
                        None => line.add("  up to date", Style::QUIET),
                    }
                    line.add("   ", Style::NONE);
                    let start = line.width();
                    let label = match &state.newer_version {
                        Some(newer) => format!("  Update to {newer}…  "),
                        None => "  Check for updates  ".into(),
                    };
                    line.add(label, primary(is_focused));
                    panel.mark(start..line.width(), Click::Part(row.index()));
                } else {
                    let chosen = row.choice(&state);
                    for (index, choice) in row.choices().iter().enumerate() {
                        let start = line.width();
                        // The colour choices show their own colour.
                        if row == SettingsRow::Accent {
                            let chip = if index == chosen {
                                Style::CHIP
                            } else {
                                Style::NONE
                            };
                            line.add(" ■", Style::swatch(Accent::ALL[index]) | chip);
                        }
                        let (text, style) = self.segment(choice, index == chosen, is_focused);
                        line.add(text, style);
                        panel.mark(start..line.width(), Click::Option(row.index() * 10 + index));
                        line.add(" ", Style::NONE);
                    }
                }
                let why = if is_focused {
                    wrap(
                        &row.meaning(&state),
                        if inline {
                            inner - why_column
                        } else {
                            inner - 4
                        },
                    )
                } else {
                    Vec::new()
                };
                if inline {
                    if is_focused {
                        beside = why;
                    }
                    add(&mut panel, &mut beside, line);
                } else {
                    panel.push(line);
                    for piece in why {
                        panel.push(Line::text(format!("    {piece}"), Style::QUIET));
                    }
                }
            }
        }
        add(&mut panel, &mut beside, Line::new());
        let shells = match (state.terminals, state.shell_ready) {
            (_, true) => "This terminal gets your keys.",
            (true, false) => "Open a new terminal to get your keys there.",
            (false, false) => "Not connected: turn Terminals on above.",
        };
        let mut shell_line = Line::text("Shells", Style::QUIET | Style::STRONG);
        shell_line.pad(column);
        shell_line.add(
            if state.shell_ready { "✓ " } else { "○ " },
            if state.shell_ready {
                Style::GOOD
            } else {
                Style::QUIET
            },
        );
        shell_line.add(
            shells,
            if state.shell_ready {
                Style::NONE
            } else {
                Style::QUIET
            },
        );
        add(&mut panel, &mut beside, shell_line);
        add(&mut panel, &mut beside, Line::new());
        let mut uninstall = Line::text("  ", Style::NONE);
        let start = uninstall.width();
        uninstall.add(
            format!("  {}  ", SettingsRow::Uninstall.title(&state)),
            danger(focused == SettingsRow::Uninstall),
        );
        panel.mark(
            start..uninstall.width(),
            Click::Part(SettingsRow::Uninstall.index()),
        );
        panel.push(uninstall);
        if focused == SettingsRow::Uninstall {
            for piece in wrap(&SettingsRow::Uninstall.meaning(&state), inner - 4) {
                panel.push(Line::text(format!("    {piece}"), Style::QUIET));
            }
        }
        Some(panel)
    }

    /// One choice of a row of choices: tinted, and the chosen one in the accent; without
    /// colours, the chosen one sits in brackets.
    pub fn segment(&self, text: &str, chosen: bool, focused: bool) -> (String, Style) {
        if !self.draws_surfaces {
            return if chosen {
                (format!("[{text}]"), Style::ACCENT | Style::STRONG)
            } else {
                (format!(" {text} "), Style::NONE)
            };
        }
        if !chosen {
            return (format!(" {text} "), Style::CHIP | Style::QUIET);
        }
        (format!(" {text} "), primary(focused))
    }

    /// A row of choices, each clickable as `Click::Option(base + index)`.
    fn segments(
        &self,
        choices: &[String],
        chosen: usize,
        focused: bool,
        base: usize,
        panel: &mut Panel,
        bar: bool,
    ) {
        let mut line = Line::new();
        for (index, choice) in choices.iter().enumerate() {
            if index > 0 {
                line.add(" ", Style::NONE);
            }
            let start = line.width();
            let (text, style) = self.segment(choice, index == chosen, focused);
            line.add(text, style);
            panel.mark(start..line.width(), Click::Option(base + index));
        }
        panel.add(line, None, bar);
    }

    // MARK: - Dialogs

    /// The open dialog, and where it goes when not in the middle. In a short window the add
    /// dialog drops its spacing so its buttons stay on screen.
    fn dialog_panel(
        &self,
        width: usize,
        height: usize,
    ) -> Option<(Panel, Option<usize>, Option<usize>)> {
        let dialog_width = width.saturating_sub(4).min(66);
        let roomy = height >= 28;
        let dialog = |title: &str, is_danger: bool, width: Option<usize>| {
            let mut panel = Panel::new(
                title,
                if is_danger { Style::BAD } else { Style::LINE },
                width.unwrap_or(dialog_width),
            );
            panel.title_style = if is_danger {
                Style::BAD | Style::STRONG
            } else {
                Style::STRONG
            };
            panel.surface = Style::RAISED;
            panel.corner = Some(Line::text("esc", Style::QUIET));
            panel
        };
        let heading = |text: &str, on: bool| {
            Line::text(
                text,
                if on {
                    Style::ACCENT | Style::STRONG
                } else {
                    Style::STRONG
                },
            )
        };
        let paragraph = |panel: &mut Panel, text: &str, style: Style, room: usize| {
            for piece in wrap(text, room) {
                panel.push(Line::text(piece, style));
            }
        };
        let store = self.store();
        let panel = match &self.mode {
            Mode::Browse | Mode::Search | Mode::Settings(..) => return None,
            Mode::Add(form) => {
                use crate::screen::AddPart;
                let mut panel = dialog("Add a key", false, None);
                if roomy {
                    panel.push(Line::new());
                }
                let on_name = form.focus == AddPart::Name;
                panel.add(heading("Name", on_name), Some(Click::Part(0)), on_name);
                panel.add_field(
                    &form.name.input,
                    false,
                    "OPENAI_API_KEY",
                    on_name,
                    Some(Click::Part(0)),
                );
                panel.add(
                    hint_line(
                        form.name.error.as_deref(),
                        "Letters, digits and _. Typing gpt-key gives GPT_KEY.",
                    ),
                    None,
                    on_name,
                );
                if roomy {
                    panel.push(Line::new());
                }
                let on_value = form.focus == AddPart::Value;
                panel.add(heading("Value", on_value), Some(Click::Part(1)), on_value);
                panel.add_field(
                    &form.value.input,
                    true,
                    "Paste or type it",
                    on_value,
                    Some(Click::Part(1)),
                );
                panel.add(
                    hint_line(
                        form.value.error.as_deref(),
                        "Hidden as you type: only its length shows.",
                    ),
                    None,
                    on_value,
                );
                if roomy {
                    panel.push(Line::new());
                }
                let on_scope = form.focus == AddPart::Scope;
                panel.add(heading("Goes to", on_scope), Some(Click::Part(2)), on_scope);
                let scopes: Vec<String> = KeyScope::ALL
                    .iter()
                    .map(|s| format!("{} {}", scope_symbol(*s), scope_label(*s)))
                    .collect();
                self.segments(&scopes, form.scope, on_scope, 0, &mut panel, on_scope);
                let meaning = scope_meaning(KeyScope::ALL[form.scope], "NAME", self.gives_apps());
                for piece in wrap(&format!("{}.", capitalized_first(&meaning)), panel.inner()) {
                    panel.add(Line::text(piece, Style::QUIET), None, on_scope);
                }
                if roomy {
                    panel.push(Line::new());
                }
                let on_profile = form.focus == AddPart::Profile;
                panel.add(
                    heading("Profile", on_profile),
                    Some(Click::Part(3)),
                    on_profile,
                );
                let mut choices = vec!["none".to_owned()];
                choices.extend(
                    self.profile_view
                        .choices()
                        .iter()
                        .map(|p| p.name().to_owned()),
                );
                self.segments(
                    &choices,
                    form.profile,
                    on_profile,
                    10,
                    &mut panel,
                    on_profile,
                );
                let typed = KeyName::new(&form.name.input.text())
                    .map(|n| n.as_str().to_owned())
                    .unwrap_or("NAME".into());
                let saved = match self.profile_in_form(form) {
                    Some(profile) => format!(
                        "Saved as {typed}{}: fills {typed} when {profile} is on.",
                        profile.suffix()
                    ),
                    None => format!("Saved as {typed}."),
                };
                panel.add(
                    Line::text(fit(&saved, panel.inner()), Style::QUIET),
                    None,
                    on_profile,
                );
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Cancel".into(),
                        secondary(form.focus == AddPart::Cancel),
                        Click::Key(Key::Escape),
                    ),
                    (
                        "Add key".into(),
                        primary(form.focus == AddPart::Add),
                        Click::Key(Key::Control('s')),
                    ),
                ]);
                panel
            }
            Mode::Rename(name, field) => {
                let mut panel = dialog("Rename", false, None);
                panel.push(Line::new());
                let mut label = Line::plain_text("New name for ");
                label.add(name.as_str(), Style::STRONG);
                panel.push(label);
                panel.add_field(&field.input, false, "", true, None);
                panel.push(hint_line(
                    field.error.as_deref(),
                    "Shells and apps get the key under its new name.",
                ));
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    ("Rename".into(), primary(true), Click::Key(Key::Enter)),
                ]);
                panel
            }
            Mode::NewValue(name, field) => {
                let mut panel = dialog("New value", false, None);
                panel.push(Line::new());
                let mut label = Line::plain_text("A new value for ");
                label.add(name.as_str(), Style::STRONG);
                panel.push(label);
                panel.add_field(&field.input, true, "Paste or type it", true, None);
                panel.push(hint_line(
                    field.error.as_deref(),
                    "Hidden as you type: only its length shows.",
                ));
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    ("Save".into(), primary(true), Click::Key(Key::Enter)),
                ]);
                panel
            }
            Mode::ImportFile(field) => {
                let mut panel = dialog("Import keys", false, None);
                panel.push(Line::new());
                panel.push(Line::plain_text(
                    "A .env, .json or .csv file, or a shell startup file",
                ));
                panel.add_field(
                    &field.input,
                    false,
                    ".env, keys.json or ~/.zshrc",
                    true,
                    None,
                );
                panel.push(hint_line(
                    field.error.as_deref(),
                    "Keys already in Keynook keep their value.",
                ));
                let suggestions: Vec<String> =
                    (self.services.import_suggestions)(&field.input.text())
                        .into_iter()
                        .take(4)
                        .collect();
                if !suggestions.is_empty() {
                    panel.push(Line::new());
                    for (index, suggestion) in suggestions.iter().enumerate() {
                        let mut line = Line::text("  ", Style::NONE);
                        line.add(
                            fit(suggestion, panel.inner() - 10),
                            if index == 0 {
                                Style::STRONG
                            } else {
                                Style::QUIET
                            },
                        );
                        if index == 0 {
                            line.pad(panel.inner() - 3);
                            line.add("tab", Style::QUIET);
                        }
                        panel.push(line);
                    }
                }
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    ("Import".into(), primary(true), Click::Key(Key::Enter)),
                ]);
                panel
            }
            Mode::Scope(name, choice) => {
                let mut panel = dialog("Where it goes", false, None);
                panel.push(Line::new());
                let mut label = Line::plain_text("Where should ");
                label.add(name.as_str(), Style::STRONG);
                label.add(" go?", Style::NONE);
                panel.push(label);
                let current = self.rows.iter().find(|r| r.name == *name).map(|r| r.scope);
                for (index, scope) in KeyScope::ALL.iter().enumerate() {
                    panel.push(Line::new());
                    let is_chosen = index == *choice;
                    let surface = if is_chosen && self.draws_surfaces {
                        Style::SELECTED
                    } else {
                        Style::NONE
                    };
                    let mut option = Line::new();
                    option.add(
                        if is_chosen { "● " } else { "○ " },
                        if is_chosen {
                            Style::ACCENT
                        } else {
                            Style::QUIET
                        },
                    );
                    option.add(
                        scope_label(*scope),
                        if is_chosen {
                            Style::ACCENT | Style::STRONG
                        } else {
                            Style::STRONG
                        },
                    );
                    if Some(*scope) == current {
                        option.add("  now", Style::QUIET);
                    }
                    option.pad(panel.inner() - 1);
                    option.add(format!("{}", index + 1), Style::QUIET);
                    panel.add(option.styled(surface), Some(Click::Option(index)), false);
                    let meaning = scope_meaning(*scope, name.as_str(), self.gives_apps());
                    for piece in wrap(
                        &format!("{}.", capitalized_first(&meaning)),
                        panel.inner() - 2,
                    ) {
                        let mut more = Line::text(format!("  {piece}"), Style::QUIET);
                        more.pad(panel.inner());
                        panel.add(more.styled(surface), Some(Click::Option(index)), false);
                    }
                }
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    ("Save".into(), primary(true), Click::Key(Key::Enter)),
                ]);
                panel
            }
            Mode::Delete(name, delete_focused) => {
                let mut panel = dialog(&format!("Delete {name}?"), true, None);
                panel.push(Line::new());
                let reach = if self.gives_apps() {
                    "new terminals and the apps you open next"
                } else {
                    "new terminals"
                };
                let inner = panel.inner();
                paragraph(
                    &mut panel,
                    &format!("It leaves the {store}, {reach}. This can't be undone."),
                    Style::NONE,
                    inner,
                );
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Keep it".into(),
                        secondary(!delete_focused),
                        Click::Key(Key::Escape),
                    ),
                    (
                        "Delete key".into(),
                        danger(*delete_focused),
                        Click::Key(Key::Character('y')),
                    ),
                ]);
                panel
            }
            Mode::Checks(checks) => {
                let mut panel = dialog("Checks", false, Some(width.saturating_sub(8).min(96)));
                panel.push(Line::new());
                for line in checks_body(checks, panel.inner()) {
                    panel.push(line);
                }
                panel
            }
            Mode::Setup {
                terminals,
                apps,
                focus,
            } => {
                let mut panel = dialog("Set up Keynook", false, None);
                panel.corner = None;
                panel.push(Line::new());
                let inner = panel.inner();
                let gives_apps = self.gives_apps();
                let intro = if gives_apps {
                    format!(
                        "Keynook keeps your API keys in the {store} and hands them to your terminals and apps. Choose where they go:"
                    )
                } else {
                    format!(
                        "Keynook keeps your API keys in the {store} and hands them to your terminals. Choose what to set up:"
                    )
                };
                paragraph(&mut panel, &intro, Style::NONE, inner);
                let file = self
                    .services
                    .settings
                    .as_ref()
                    .map(|s| (s.load)().shell_file)
                    .unwrap_or_else(|| "~/.zshrc".into());
                let terminals_meaning = if *terminals {
                    format!(
                        "Adds one marked line to {file}; new terminals get your keys, and changes reach new tabs at once."
                    )
                } else if *apps && gives_apps {
                    format!(
                        "Leaves {file} alone. Terminal apps you open after login still get keys that go everywhere, through Apps; after a change, reopen the terminal app. Keys for shells only need this."
                    )
                } else {
                    format!("Leaves {file} alone; terminals won't get your keys.")
                };
                let (apps_title, apps_meaning) = if gives_apps {
                    (
                        "Apps",
                        "At each login, gives your keys to the apps you open, like your editor."
                            .to_owned(),
                    )
                } else {
                    ("Updates at logon", "At each logon, installs new versions of Keynook. Apps don't get keys on this system.".to_owned())
                };
                let parts = [
                    (
                        SetupPart::Terminals,
                        *terminals,
                        "Terminals",
                        terminals_meaning,
                    ),
                    (SetupPart::Apps, *apps, apps_title, apps_meaning),
                ];
                for (part, on, title, meaning) in parts {
                    panel.push(Line::new());
                    let is_focused = part == *focus;
                    let style = if is_focused {
                        Style::ACCENT | Style::STRONG
                    } else {
                        Style::STRONG
                    };
                    let mut line = Line::new();
                    line.add(if on { "[x] " } else { "[ ] " }, style);
                    line.add(title, style);
                    panel.add(line, Some(Click::Part(part.index())), is_focused);
                    for piece in wrap(&meaning, inner - 4) {
                        panel.add(
                            Line::text(format!("    {piece}"), Style::QUIET),
                            Some(Click::Part(part.index())),
                            is_focused,
                        );
                    }
                }
                panel.push(Line::new());
                panel.push(Line::text(
                    "Change either one later in Settings (,).",
                    Style::QUIET,
                ));
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Not now".into(),
                        secondary(*focus == SetupPart::NotNow),
                        Click::Part(SetupPart::NotNow.index()),
                    ),
                    (
                        "Set up".into(),
                        primary(*focus == SetupPart::SetUp),
                        Click::Key(Key::Character('y')),
                    ),
                ]);
                panel
            }
            Mode::Uninstall(focus) => {
                let mut panel = dialog("Uninstall Keynook?", true, None);
                panel.push(Line::new());
                let count = self
                    .services
                    .settings
                    .as_ref()
                    .map_or(self.rows.len(), |s| (s.load)().key_count);
                let keys = if count == 1 {
                    "your key".to_owned()
                } else {
                    format!("your {count} keys")
                };
                panel.push(Line::plain_text("This removes:"));
                let first = if self.gives_apps() {
                    format!("{keys} in the {store}, and the values it gave apps")
                } else {
                    format!("{keys} in the {store}")
                };
                let login = if self.gives_apps() {
                    "the login item"
                } else {
                    "the logon task"
                };
                for item in [
                    first.as_str(),
                    "its line in your shell startup file",
                    login,
                    "its settings and log",
                    "the keynook program",
                ] {
                    let mut line = Line::text("  – ", Style::BAD);
                    line.add(item, Style::NONE);
                    panel.push(line);
                }
                panel.push(Line::new());
                let inner = panel.inner();
                paragraph(
                    &mut panel,
                    "Deleted keys can't be brought back. Export first saves them to a .env, .json or .csv file.",
                    Style::QUIET,
                    inner,
                );
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Keep Keynook".into(),
                        secondary(*focus == UninstallPart::Keep),
                        Click::Key(Key::Escape),
                    ),
                    (
                        "Export first…".into(),
                        secondary(*focus == UninstallPart::Export),
                        Click::Part(UninstallPart::Export.index()),
                    ),
                    (
                        "Uninstall".into(),
                        danger(*focus == UninstallPart::Uninstall),
                        Click::Key(Key::Character('y')),
                    ),
                ]);
                panel
            }
            Mode::Update {
                version: newer,
                install_focused,
                ..
            } => {
                let mut panel = dialog("Update available", false, None);
                panel.push(Line::new());
                let current = self.services.settings.as_ref().map(|s| (s.load)().version);
                let mut versions = Line::new();
                if let Some(current) = &current {
                    versions.add(format!(" {current} "), Style::CHIP | Style::STRONG);
                    versions.add(" → ", Style::QUIET);
                }
                versions.add(
                    format!(" {newer} "),
                    Style::CHIP | Style::ACCENT | Style::STRONG,
                );
                panel.push(versions);
                panel.push(Line::new());
                let have = current
                    .map(|c| format!(" You have {c}."))
                    .unwrap_or_default();
                panel.push(Line::plain_text(format!("Keynook {newer} is out.{have}")));
                let inner = panel.inner();
                paragraph(
                    &mut panel,
                    "Update now closes this screen, installs it and opens Keynook again. Your keys and settings stay as they are.",
                    Style::QUIET,
                    inner,
                );
                panel.push(Line::new());
                let mut news = Line::text("What's new  ", Style::QUIET);
                news.add("github.com/tyldra/keynook/releases", Style::ACCENT);
                panel.push(news);
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Later".into(),
                        secondary(!install_focused),
                        Click::Key(Key::Escape),
                    ),
                    (
                        "Update now".into(),
                        primary(*install_focused),
                        Click::Key(Key::Character('y')),
                    ),
                ]);
                panel
            }
            Mode::Actions(name, focus) => {
                let mut panel = dialog(name.as_str(), false, Some(dialog_width.min(40)));
                panel.corner = None;
                for (index, action) in KeyAction::ALL.iter().enumerate() {
                    if *action == KeyAction::Delete {
                        panel.add_rule();
                    }
                    let mut line = Line::new();
                    let is_focused = index == *focus;
                    line.add(if is_focused { "› " } else { "  " }, Style::ACCENT);
                    let title = action.title(self.shown_values.is_some());
                    let style = match (*action == KeyAction::Delete, is_focused) {
                        (true, true) => Style::BAD | Style::STRONG,
                        (true, false) => Style::BAD,
                        (false, true) => Style::ACCENT | Style::STRONG,
                        (false, false) => Style::NONE,
                    };
                    line.add(title, style);
                    line.pad(panel.inner() - action.label().chars().count());
                    line.add(action.label(), Style::QUIET);
                    let surface = if is_focused && self.draws_surfaces {
                        Style::SELECTED
                    } else {
                        Style::NONE
                    };
                    panel.add(line.styled(surface), Some(Click::Part(index)), false);
                }
                // Beside the row it's for: under it, or over it near the bottom.
                let row_top = (if Self::is_tall(height) { 5 } else { 4 })
                    + self.cursor.saturating_sub(self.scroll);
                let tall = panel.lines.len() + 2;
                let top = if row_top + 1 + tall < height {
                    row_top + 1
                } else {
                    row_top.saturating_sub(tall).max(1)
                };
                let left = width.saturating_sub(panel.width + 2).min(28);
                return Some((panel, Some(top), Some(left)));
            }
            Mode::Palette(field, focus) => {
                let mut panel = dialog("Commands", false, Some(width.saturating_sub(6).min(72)));
                let all = self.palette_commands("");
                let found = self.palette_commands(&field.input.text());
                let inner = panel.inner();
                let mut prompt = Line::new();
                prompt.add("❯ ", Style::ACCENT);
                let (shown, caret) = field.input.visible(inner - 14);
                prompt.add(shown, Style::NONE);
                if field.input.is_empty() {
                    prompt.add("Type an action or a key's name", Style::QUIET);
                }
                prompt.pad(inner - 9);
                let counter = format!("{} / {}", found.len(), all.len());
                prompt.pad(inner - counter.chars().count());
                prompt.add(counter, Style::QUIET);
                panel.set_caret(2 + caret, true);
                panel.push(prompt);
                panel.add_rule();
                if found.is_empty() {
                    panel.push(Line::text("Nothing matches.", Style::QUIET));
                }
                let first = focus.saturating_sub(9).min(found.len().saturating_sub(10));
                for (index, command) in found.iter().enumerate().skip(first).take(10) {
                    let is_focused = index == *focus;
                    let mut line = Line::new();
                    line.add(if is_focused { "› " } else { "  " }, Style::ACCENT);
                    line.add(
                        fit(&command.title, inner - 14),
                        if is_focused {
                            Style::STRONG
                        } else {
                            Style::NONE
                        },
                    );
                    line.pad(inner - command.label.chars().count());
                    line.add(command.label.clone(), Style::QUIET);
                    let surface = if is_focused && self.draws_surfaces {
                        Style::SELECTED
                    } else {
                        Style::NONE
                    };
                    panel.add(line.styled(surface), Some(Click::Part(index)), false);
                }
                return Some((panel, Some(2), None));
            }
            Mode::Profile(form) => {
                let mut panel = dialog("Profile", false, None);
                let inner = panel.inner();
                panel.push(Line::new());
                panel.push(Line::text(
                    fit(
                        "Which key fills each name: NAME, or NAME_DEV for dev.",
                        inner,
                    ),
                    Style::QUIET,
                ));
                panel.push(Line::new());
                let on_pick = form.focus == ProfilePart::Pick;
                panel.add(heading("Profile", on_pick), None, on_pick);
                let choices = self.profile_view.choices();
                let mut names = vec!["none".to_owned()];
                names.extend(choices.iter().map(|p| p.name().to_owned()));
                self.segments(&names, form.pick, on_pick, 0, &mut panel, on_pick);
                panel.push(Line::new());
                let on_reach = form.focus == ProfilePart::Reach;
                let reaches = self.profile_reaches();
                panel.add(heading("Where", on_reach), None, on_reach);
                let reach_names: Vec<String> = reaches
                    .iter()
                    .map(|r| {
                        if *r == ProfileReach::Folder {
                            "this folder".into()
                        } else {
                            "everywhere".into()
                        }
                    })
                    .collect();
                self.segments(&reach_names, form.reach, on_reach, 10, &mut panel, on_reach);
                let reach = reaches
                    .get(form.reach)
                    .copied()
                    .unwrap_or(ProfileReach::Everywhere);
                let meaning = match reach {
                    ProfileReach::Folder => format!(
                        "Every terminal in {}, at its next command.",
                        self.profile_view.project.as_deref().unwrap_or("this folder")
                    ),
                    ProfileReach::Everywhere if self.gives_apps() => {
                        "Every terminal in any folder, and apps you open from now on. Reopen open apps to give them the values.".into()
                    }
                    ProfileReach::Everywhere => "Every terminal in any folder, at its next command.".into(),
                };
                for piece in wrap(&meaning, inner) {
                    panel.add(Line::text(piece, Style::QUIET), None, on_reach);
                }
                if self.profile_view.source == Some(ProfileSource::Terminal)
                    && let Some(profile) = &self.profile_view.profile
                {
                    panel.push(Line::new());
                    paragraph(
                        &mut panel,
                        &format!(
                            "This terminal stays on {profile}, set with keynook profile --here."
                        ),
                        Style::WARN,
                        inner,
                    );
                }
                let picked = form
                    .pick
                    .checked_sub(1)
                    .and_then(|i| choices.get(i).cloned());
                let changes = self.profile_changes(picked.as_ref());
                panel.push(Line::new());
                panel.push(Line::text("Changes", Style::QUIET | Style::STRONG));
                if changes.is_empty() {
                    panel.push(Line::text("No name changes its key.", Style::QUIET));
                }
                for change in changes.iter().take(4) {
                    let mut line = Line::plain_text(fit(change.name.as_str(), inner - 22));
                    line.pad(inner - 20);
                    line.add(change.from.clone(), Style::QUIET);
                    line.add(" → ", Style::QUIET);
                    let style = if change.to == Profile::prod().suffix() {
                        Style::WARN | Style::STRONG
                    } else {
                        Style::STRONG
                    };
                    line.add(change.to.clone(), style);
                    panel.push(line);
                }
                if changes.len() > 4 {
                    panel.push(Line::text(
                        format!("and {} more", changes.len() - 4),
                        Style::QUIET,
                    ));
                }
                panel.push(Line::new());
                let apply = match &picked {
                    Some(profile) => format!("Switch to {profile}"),
                    None => "Turn it off".into(),
                };
                panel.add_buttons(vec![
                    (
                        "Cancel".into(),
                        secondary(form.focus == ProfilePart::Cancel),
                        Click::Part(ProfilePart::Cancel.index()),
                    ),
                    (
                        apply,
                        primary(form.focus != ProfilePart::Cancel),
                        Click::Part(ProfilePart::Apply.index()),
                    ),
                ]);
                panel
            }
            Mode::ExportFile(field, _) => {
                let mut panel = dialog("Export keys", false, None);
                panel.push(Line::new());
                panel.push(Line::plain_text("The file to write: .env, .json or .csv"));
                panel.add_field(&field.input, false, "~/Desktop/keys.env", true, None);
                if let Some(error) = &field.error {
                    panel.push(hint_line(Some(error), ""));
                } else {
                    let inner = panel.inner();
                    paragraph(
                        &mut panel,
                        "! Values are written in plain text, readable only by you. Delete the file when you're done.",
                        Style::WARN,
                        inner,
                    );
                }
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    ("Export".into(), primary(true), Click::Key(Key::Enter)),
                ]);
                panel
            }
            Mode::Help => {
                let mut panel = dialog(
                    "Keys and mouse",
                    false,
                    Some(width.saturating_sub(6).min(100)),
                );
                panel.push(Line::new());
                for line in help_body(panel.inner(), self.gives_apps()) {
                    panel.push(line);
                }
                panel
            }
        };
        Some((panel, None, None))
    }

    /// The names whose key changes when `profile` is on instead of the one on now.
    pub fn profile_changes(&self, profile: Option<&Profile>) -> Vec<ProfileChange> {
        let mut bases: Vec<KeyName> = Vec::new();
        for item in list_items(
            &self.rows,
            &self.grouping_profiles(),
            &Default::default(),
            "",
        ) {
            if let Some(base) = item.base()
                && !bases.contains(&base)
            {
                bases.push(base);
            }
        }
        bases
            .into_iter()
            .filter_map(|base| {
                let now = self.profile_in_use(&base);
                let next = profile.and_then(|candidate| {
                    let name = candidate.variant(&base)?;
                    self.rows
                        .iter()
                        .any(|r| r.name == name)
                        .then(|| candidate.clone())
                });
                if now == next {
                    return None;
                }
                let suffix =
                    |p: Option<Profile>| p.map_or_else(|| "itself".to_owned(), |p| p.suffix());
                Some(ProfileChange {
                    name: base,
                    from: suffix(now),
                    to: suffix(next),
                })
            })
            .collect()
    }
}

/// A value with control characters made harmless: one would reach the terminal as a command.
pub fn printable(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn checks_body(checks: &[DoctorCheck], width: usize) -> Vec<Line> {
    let mut lines = Vec::new();
    let title_width = checks
        .iter()
        .map(|c| c.title.chars().count())
        .max()
        .unwrap_or(0);
    for check in checks {
        let mut line = Line::new();
        match check.level {
            Level::Ok => line.add("✓", Style::GOOD),
            Level::Warning => line.add("!", Style::WARN),
            Level::Failure => line.add("×", Style::BAD),
        }
        line.add("  ", Style::NONE);
        line.add(format!("{:<title_width$}", check.title), Style::STRONG);
        line.add("  ", Style::NONE);
        let indent = 3 + title_width + 2;
        let room = 20.max(width.saturating_sub(indent));
        let quiet = if check.level == Level::Ok {
            Style::QUIET
        } else {
            Style::NONE
        };
        let summary = wrap(&check.summary, room);
        if let Some(first) = summary.first() {
            line.add(first.clone(), quiet);
        }
        lines.push(line);
        let pad = " ".repeat(indent);
        for more in summary.iter().skip(1) {
            lines.push(Line::text(format!("{pad}{more}"), quiet));
        }
        if let Some(fix) = &check.fix {
            for piece in wrap(&format!("→ {fix}"), room) {
                lines.push(Line::text(format!("{pad}{piece}"), Style::WARN));
            }
        }
    }
    lines
}

/// Every key, in columns as wide as the dialog allows.
fn help_body(width: usize, gives_apps: bool) -> Vec<Line> {
    type Group = (&'static str, Vec<(&'static str, &'static str)>);
    let selected: Group = (
        "The selected key",
        vec![
            ("⏎", "copy; the clipboard clears itself"),
            ("e", "give it a new value"),
            ("s", "choose where it goes"),
            ("r", "rename it"),
            ("d", "delete it"),
            ("space", "every action; or right-click it"),
            ("← →", "fold its profiles"),
        ],
    );
    let mut every = vec![
        ("↑ ↓  j k", "move"),
        ("/", "search"),
        ("⌃K", "every command"),
        ("tab", "show or hide every value"),
        ("P", "switch the profile"),
        ("a", "add a key"),
        ("i", "import .env, .json or .csv"),
        ("x", "export to a file"),
        ("p", "publish to apps"),
        ("c", "run the checks"),
        (",", "settings"),
        ("esc", "go back"),
        ("q", "quit"),
    ];
    if !gives_apps {
        every.retain(|(key, _)| *key != "p");
    }
    let everything: Group = ("Everywhere", every);
    let typing: Group = (
        "In a dialog",
        vec![
            ("tab  ⏎", "next part"),
            ("← →", "choose an option or a button"),
            ("⌃S", "add the key from any part"),
            ("⌥← ⌥→", "move by word"),
            ("⌃A  ⌃E", "go to the start or end"),
            ("⌃W  ⌥⌫", "delete a word"),
            ("⌃U", "delete to the start"),
        ],
    );
    let mouse: Group = (
        "Mouse",
        vec![
            ("click", "select, or press"),
            ("double-click", "copy"),
            ("right-click", "actions"),
            ("scroll", "move"),
        ],
    );
    fn lines(groups: &[&Group], width: usize) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        for (title, keys) in groups {
            if !lines.is_empty() {
                lines.push(Line::new());
            }
            lines.push(Line::text(*title, Style::QUIET | Style::STRONG));
            let key_width = keys
                .iter()
                .map(|(k, _)| k.chars().count())
                .max()
                .unwrap_or(0)
                + 2;
            for (key, meaning) in keys {
                let mut line = Line::new();
                line.add(*key, Style::STRONG);
                line.pad(key_width);
                line.add(
                    fit(meaning, 4.max(width.saturating_sub(key_width))),
                    Style::QUIET,
                );
                lines.push(line);
            }
        }
        lines
    }
    let mut body: Vec<Line> = if width >= 76 {
        let half = (width - 4) / 2;
        let left = lines(&[&selected, &typing], half);
        let right = lines(&[&everything, &mouse], half);
        (0..left.len().max(right.len()))
            .map(|index| {
                let mut line = Line::new();
                if let Some(l) = left.get(index) {
                    line.spans.extend(l.spans.iter().cloned());
                }
                line.pad(half + 4);
                if let Some(r) = right.get(index) {
                    line.spans.extend(r.spans.iter().cloned());
                }
                line
            })
            .collect()
    } else {
        lines(&[&selected, &everything, &typing, &mouse], width)
    };
    body.push(Line::new());
    body.push(Line::text(
        "Values never show unless you press tab. In a script, use keynook get NAME.",
        Style::QUIET,
    ));
    body
}
