//! The Profiles page: every profile, which one is on, and the keys in each, with what can be
//! done to them. It takes the keys panel's place, like Settings, and opens with p.

use keynook_core::project::Profile;
use keynook_core::{KeyName, KeynookError, Vault};

use crate::drawing::{chip_style, danger, hint_line, primary, secondary};
use crate::key::Key;
use crate::panel::{Click, Panel};
use crate::screen::{Field, KeynookScreen, Mode, ProfileForm, ProfilePart, Tone};
use crate::style::{Line, Style, fit, wrap};

/// A change to the profiles. The screen asks its services to make it, so the keynook command
/// can keep Settings in step when the profile that's on everywhere is renamed or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileEdit {
    New(Profile),
    Rename(Profile, Profile),
    Delete(Profile),
    Put {
        key: KeyName,
        fills: KeyName,
        profile: Profile,
    },
    Take(KeyName),
}

/// Makes `edit` with the vault alone, and says what it did.
pub fn edit_with_vault(vault: &Vault, edit: ProfileEdit) -> Result<String, KeynookError> {
    Ok(match edit {
        ProfileEdit::New(profile) => {
            vault.create_profile(&profile)?;
            format!("Made the profile {profile}.")
        }
        ProfileEdit::Rename(old, new) => {
            let renamed = vault.rename_profile(&old, &new)?;
            renamed_words(&old, &new, renamed.len())
        }
        ProfileEdit::Delete(profile) => {
            let released = vault.delete_profile(&profile)?;
            deleted_words(&profile, released.len())
        }
        ProfileEdit::Put {
            key,
            fills,
            profile,
        } => {
            vault.put_in_profile(&key, &fills, &profile)?;
            format!("{key} is now the {profile} value of {fills}.")
        }
        ProfileEdit::Take(key) => {
            vault.take_from_profile(&key)?;
            format!("{key} is a key of its own now, in no profile.")
        }
    })
}

pub fn renamed_words(old: &Profile, new: &Profile, keys: usize) -> String {
    match keys {
        0 => format!("Renamed {old} to {new}."),
        1 => format!("Renamed {old} to {new}, and its key to match."),
        n => format!("Renamed {old} to {new}, and {n} of its keys to match."),
    }
}

pub fn deleted_words(profile: &Profile, keys: usize) -> String {
    match keys {
        0 => format!("Deleted the profile {profile}."),
        1 => format!("Deleted the profile {profile}. Its key stays, as a key of its own."),
        n => format!("Deleted the profile {profile}. Its {n} keys stay, as keys of their own."),
    }
}

/// One line of the Profiles page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileLine {
    Profile(Profile),
    /// A key in the profile above it, and the name it fills.
    Member {
        profile: Profile,
        key: KeyName,
        fills: KeyName,
    },
    New,
}

/// The parts of the dialog that puts a key in a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutPart {
    Key,
    Fills,
}

/// Puts one of the keys in no profile into `profile`, filling the name typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutForm {
    pub profile: Profile,
    /// The chosen key's place among `KeynookScreen::loose_keys`.
    pub pick: usize,
    pub fills: Field,
    pub focus: PutPart,
}

impl KeynookScreen {
    /// Every profile with its keys under it, then the line that makes a new one.
    pub fn profile_lines(&self) -> Vec<ProfileLine> {
        let mut lines = Vec::new();
        for profile in &self.book.profiles {
            lines.push(ProfileLine::Profile(profile.clone()));
            for member in self.book.members_of(profile) {
                if self.rows.iter().any(|r| r.name == member.key) {
                    lines.push(ProfileLine::Member {
                        profile: profile.clone(),
                        key: member.key.clone(),
                        fills: member.fills.clone(),
                    });
                }
            }
        }
        lines.push(ProfileLine::New);
        lines
    }

    /// The keys in no profile, which the put dialog offers.
    pub fn loose_keys(&self) -> Vec<KeyName> {
        self.rows
            .iter()
            .filter(|r| self.book.member(&r.name).is_none())
            .map(|r| r.name.clone())
            .collect()
    }

    /// Opens the page on the profile that's on, or the first.
    pub fn open_profiles(&mut self) {
        let lines = self.profile_lines();
        let on = self.profile_view.profile.clone();
        let cursor = lines
            .iter()
            .position(|l| matches!(l, ProfileLine::Profile(p) if Some(p) == on.as_ref()))
            .unwrap_or(0);
        self.mode = Mode::Profiles(cursor);
    }

    /// The page's line under the cursor.
    pub fn profile_line(&self, cursor: usize) -> Option<ProfileLine> {
        self.profile_lines().into_iter().nth(cursor)
    }

    pub(crate) fn profiles_key(&mut self, cursor: usize, key: Key) {
        let count = self.profile_lines().len();
        let line = self.profile_line(cursor);
        let profile_of = |line: &Option<ProfileLine>| match line {
            Some(ProfileLine::Profile(p)) | Some(ProfileLine::Member { profile: p, .. }) => {
                Some(p.clone())
            }
            _ => None,
        };
        match key {
            Key::Escape
            | Key::Control('c')
            | Key::Character('q')
            | Key::Character('p')
            | Key::Character('P') => self.mode = Mode::Browse,
            Key::Up | Key::Character('k') | Key::BackTab => {
                self.mode = Mode::Profiles(cursor.saturating_sub(1))
            }
            Key::Down | Key::Character('j') | Key::Tab => {
                self.mode = Mode::Profiles((cursor + 1).min(count.saturating_sub(1)))
            }
            Key::Enter | Key::Character(' ') => match line {
                Some(ProfileLine::Profile(profile)) => self.switch_to(cursor, &profile),
                Some(ProfileLine::New) => self.mode = Mode::ProfileName(None, Field::default()),
                _ => self.mode = Mode::Profiles(cursor),
            },
            Key::Character('n') => self.mode = Mode::ProfileName(None, Field::default()),
            Key::Character('r') => match line {
                Some(ProfileLine::Profile(profile)) => {
                    let field = Field::with(profile.name());
                    self.mode = Mode::ProfileName(Some(profile), field);
                }
                _ => self.mode = Mode::Profiles(cursor),
            },
            Key::Character('d') | Key::Delete | Key::Backspace => match line {
                Some(ProfileLine::Profile(profile)) => {
                    self.mode = Mode::DeleteProfile(profile, false)
                }
                Some(ProfileLine::Member { key, .. }) => {
                    self.edit_profiles(ProfileEdit::Take(key), cursor)
                }
                _ => self.mode = Mode::Profiles(cursor),
            },
            Key::Character('t') => match line {
                Some(ProfileLine::Member { key, .. }) => {
                    self.edit_profiles(ProfileEdit::Take(key), cursor)
                }
                _ => self.mode = Mode::Profiles(cursor),
            },
            Key::Character('a') => match profile_of(&line) {
                Some(profile) => self.open_put(profile, cursor),
                None => self.mode = Mode::Profiles(cursor),
            },
            _ => self.mode = Mode::Profiles(cursor),
        }
    }

    /// The switch dialog, on `profile`, coming back to the page after.
    fn switch_to(&mut self, cursor: usize, profile: &Profile) {
        let Some(index) = self.profile_choices().iter().position(|c| c == profile) else {
            self.mode = Mode::Profiles(cursor);
            let names: Vec<String> = self
                .profile_choices()
                .iter()
                .map(ToString::to_string)
                .collect();
            return self.say(
                format!(
                    "This project's .keynook names its own profiles: {}.",
                    names.join(", ")
                ),
                Tone::Info,
            );
        };
        self.mode = Mode::Profile(ProfileForm {
            pick: index + 1,
            reach: 0,
            focus: ProfilePart::Apply,
            from_page: true,
        });
    }

    fn open_put(&mut self, profile: Profile, cursor: usize) {
        let loose = self.loose_keys();
        // Start on a key whose name ends the way this profile's keys do, like API_KEY_DEV in dev.
        let pick = loose
            .iter()
            .position(|k| profile.base(k).is_some())
            .unwrap_or(0);
        let Some(first) = loose.get(pick) else {
            self.mode = Mode::Profiles(cursor);
            return self.say(
                "Every key is in a profile already. Add one with a.",
                Tone::Info,
            );
        };
        let fills = profile
            .base(first)
            .map(|b| b.to_string())
            .unwrap_or_default();
        self.mode = Mode::PutKey(PutForm {
            profile,
            pick,
            fills: Field::with(&fills),
            focus: PutPart::Key,
        });
    }

    /// Asks the services to make the change, then shows the page again with it made.
    pub(crate) fn edit_profiles(&mut self, edit: ProfileEdit, cursor: usize) {
        let result = (self.services.edit_profiles)(edit);
        self.reload(None);
        let count = self.profile_lines().len();
        self.mode = Mode::Profiles(cursor.min(count.saturating_sub(1)));
        match result {
            Ok(message) => self.say(message, Tone::Done),
            Err(error) => self.fail(error),
        }
    }

    pub(crate) fn profile_name_key(
        &mut self,
        renaming: Option<Profile>,
        mut field: Field,
        key: Key,
    ) {
        if self.edit(&mut field, &key, true, false) {
            self.mode = Mode::ProfileName(renaming, field);
            return;
        }
        if matches!(key, Key::Escape | Key::Control('c')) {
            self.open_profiles();
            return;
        }
        if key != Key::Enter {
            self.mode = Mode::ProfileName(renaming, field);
            return;
        }
        let profile = match Profile::new(field.input.text().trim()) {
            Ok(profile) => profile,
            Err(error) => {
                field.error = Some(error.message);
                self.mode = Mode::ProfileName(renaming, field);
                return;
            }
        };
        if renaming.as_ref() != Some(&profile) && self.book.has(&profile) {
            field.error = Some(format!("There's already a profile called {profile}."));
            self.mode = Mode::ProfileName(renaming, field);
            return;
        }
        let edit = match renaming {
            Some(old) if old == profile => {
                self.open_profiles();
                return;
            }
            Some(old) => ProfileEdit::Rename(old, profile.clone()),
            None => ProfileEdit::New(profile.clone()),
        };
        self.edit_profiles(edit, 0);
        let at = self
            .profile_lines()
            .iter()
            .position(|l| l == &ProfileLine::Profile(profile.clone()))
            .unwrap_or(0);
        self.mode = Mode::Profiles(at);
    }

    pub(crate) fn delete_profile_key(&mut self, profile: Profile, delete_focused: bool, key: Key) {
        match key {
            Key::Left
            | Key::Right
            | Key::Tab
            | Key::BackTab
            | Key::Character('h')
            | Key::Character('l') => self.mode = Mode::DeleteProfile(profile, !delete_focused),
            Key::Character('y') | Key::Character('Y') => {
                self.edit_profiles(ProfileEdit::Delete(profile), 0)
            }
            Key::Enter if delete_focused => self.edit_profiles(ProfileEdit::Delete(profile), 0),
            Key::Enter
            | Key::Character('n')
            | Key::Character('N')
            | Key::Escape
            | Key::Control('c')
            | Key::Character('q') => self.open_profiles(),
            _ => self.mode = Mode::DeleteProfile(profile, delete_focused),
        }
    }

    pub(crate) fn put_key_key(&mut self, mut form: PutForm, key: Key) {
        let loose = self.loose_keys();
        if matches!(key, Key::Escape | Key::Control('c')) {
            self.open_profiles();
            return;
        }
        if form.focus == PutPart::Fills && self.edit(&mut form.fills, &key, true, false) {
            self.mode = Mode::PutKey(form);
            return;
        }
        match key {
            Key::Tab | Key::BackTab => {
                form.focus = if form.focus == PutPart::Key {
                    PutPart::Fills
                } else {
                    PutPart::Key
                }
            }
            Key::Up | Key::Down | Key::Character('k') | Key::Character('j')
                if form.focus == PutPart::Key && !loose.is_empty() =>
            {
                let up = matches!(key, Key::Up | Key::Character('k'));
                let count = loose.len();
                let was = loose.get(form.pick).and_then(|k| form.profile.base(k));
                form.pick = if up {
                    (form.pick + count - 1) % count
                } else {
                    (form.pick + 1) % count
                };
                // Follow the key while the name is still the one guessed from the last.
                let guessed = was.map(|b| b.to_string()).unwrap_or_default();
                if form.fills.input.text() == guessed {
                    let next = loose
                        .get(form.pick)
                        .and_then(|k| form.profile.base(k))
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    form.fills = Field::with(&next);
                }
            }
            Key::Enter if form.focus == PutPart::Key => form.focus = PutPart::Fills,
            Key::Enter => {
                let Some(chosen) = loose.get(form.pick).cloned() else {
                    self.open_profiles();
                    return;
                };
                match KeyName::new(form.fills.input.text().trim()) {
                    Ok(fills) => {
                        let profile = form.profile.clone();
                        self.edit_profiles(
                            ProfileEdit::Put {
                                key: chosen,
                                fills,
                                profile: profile.clone(),
                            },
                            0,
                        );
                        if let Some(at) = self
                            .profile_lines()
                            .iter()
                            .position(|l| l == &ProfileLine::Profile(profile.clone()))
                        {
                            self.mode = Mode::Profiles(at);
                        }
                        return;
                    }
                    Err(error) => {
                        form.fills.error = Some(error.to_string());
                        form.focus = PutPart::Fills;
                    }
                }
            }
            _ => {}
        }
        self.mode = Mode::PutKey(form);
    }

    // MARK: - Drawing

    /// The page in the keys panel's place.
    pub(crate) fn profiles_page(&self, width: usize, cursor: usize) -> Panel {
        let mut panel = Panel::new("Profiles", Style::ACCENT, width);
        panel.title_style = Style::ACCENT | Style::STRONG;
        panel.corner = Some(Line::text("esc back to keys", Style::QUIET));
        let inner = panel.inner();
        for piece in wrap(
            "A key is in a profile only when you put it there. With a profile on, its keys fill the names they're for; every other name keeps its own key.",
            inner.saturating_sub(2),
        ) {
            panel.push(Line::text(format!(" {piece}"), Style::QUIET));
        }
        panel.push(Line::new());
        let on = self.profile_view.profile.clone();
        let fills_width = self
            .book
            .members
            .iter()
            .map(|m| m.fills.as_str().len())
            .max()
            .unwrap_or(0)
            .min(inner / 2);
        for (index, item) in self.profile_lines().into_iter().enumerate() {
            let selected = index == cursor;
            let mut line = Line::text(" ", Style::NONE);
            match &item {
                ProfileLine::Profile(profile) => {
                    let is_on = on.as_ref() == Some(profile);
                    line.add(if is_on { "◆ " } else { "  " }, Style::ACCENT);
                    line.add(
                        format!(" {} ", profile.name()),
                        chip_style(profile) | Style::STRONG,
                    );
                    let count = self
                        .book
                        .members_of(profile)
                        .filter(|m| self.rows.iter().any(|r| r.name == m.key))
                        .count();
                    let mut about = match count {
                        0 => "no keys yet".to_owned(),
                        1 => "1 key".to_owned(),
                        n => format!("{n} keys"),
                    };
                    if is_on {
                        let place = self.profile_view.source_words();
                        about = if place.is_empty() {
                            format!("on · {about}")
                        } else {
                            format!("on {place} · {about}")
                        };
                    }
                    line.add(format!("  {about}"), Style::QUIET);
                }
                ProfileLine::Member { key, fills, .. } => {
                    line.add("      ", Style::NONE);
                    line.add(
                        format!("{:fills_width$}", fit(fills.as_str(), fills_width)),
                        Style::NONE,
                    );
                    line.add("  ← ", Style::LINE);
                    line.add(key.as_str(), Style::QUIET);
                }
                ProfileLine::New => {
                    line.add("  + ", Style::ACCENT);
                    line.add("New profile", Style::NONE);
                }
            }
            if selected {
                line.pad(inner);
                line = line.styled(Style::SELECTED);
            }
            panel.add(line, Some(Click::Option(index)), selected);
        }
        panel.push(Line::new());
        let about = match self.profile_line(cursor) {
            Some(ProfileLine::Profile(profile)) if on.as_ref() == Some(&profile) => {
                format!("{profile} is on. Enter switches profiles or turns it off.")
            }
            Some(ProfileLine::Profile(profile)) => {
                format!("Enter turns {profile} on. a puts a key in it.")
            }
            Some(ProfileLine::Member {
                profile,
                key,
                fills,
            }) => format!(
                "With {profile} on, {key} fills {fills}. t takes it out; it stays as a key of its own."
            ),
            _ => "Make a profile, like staging, then put keys in it.".to_owned(),
        };
        for piece in wrap(&about, inner.saturating_sub(2)) {
            panel.push(Line::text(format!(" {piece}"), Style::QUIET));
        }
        panel
    }

    /// The page's dialogs: a name for a new or renamed profile, deleting one, and putting a
    /// key in one.
    pub(crate) fn profile_dialog(&self, width: usize) -> Option<Panel> {
        let dialog = |title: &str, is_danger: bool| {
            let mut panel = Panel::new(
                title,
                if is_danger { Style::BAD } else { Style::LINE },
                width,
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
        Some(match &self.mode {
            Mode::ProfileName(renaming, field) => {
                let mut panel = dialog(
                    if renaming.is_some() {
                        "Rename profile"
                    } else {
                        "New profile"
                    },
                    false,
                );
                panel.push(Line::new());
                let mut label = Line::new();
                match renaming {
                    Some(old) => {
                        label.add("New name for ", Style::NONE);
                        label.add(old.name(), Style::STRONG);
                    }
                    None => label.add("Name", Style::NONE),
                }
                panel.push(label);
                panel.add_field(&field.input, false, "like staging", true, None);
                panel.push(hint_line(
                    field.error.as_deref(),
                    if renaming.is_some() {
                        "Its keys stay in it; a key named NAME_OLD is renamed to match."
                    } else {
                        "Letters and digits, starting with a letter."
                    },
                ));
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    (
                        if renaming.is_some() { "Rename" } else { "Make" }.into(),
                        primary(true),
                        Click::Key(Key::Enter),
                    ),
                ]);
                panel
            }
            Mode::DeleteProfile(profile, delete_focused) => {
                let mut panel = dialog(&format!("Delete the profile {profile}?"), true);
                panel.push(Line::new());
                let count = self.book.members_of(profile).count();
                let text = match count {
                    0 => "It has no keys.".to_owned(),
                    1 => "Its key stays, as a key of its own.".to_owned(),
                    n => format!("Its {n} keys stay, as keys of their own."),
                };
                for piece in wrap(&text, panel.inner()) {
                    panel.push(Line::plain_text(piece));
                }
                panel.push(Line::new());
                panel.add_buttons(vec![
                    (
                        "Keep it".into(),
                        secondary(!delete_focused),
                        Click::Key(Key::Escape),
                    ),
                    (
                        "Delete profile".into(),
                        danger(*delete_focused),
                        Click::Key(Key::Character('y')),
                    ),
                ]);
                panel
            }
            Mode::PutKey(form) => {
                let mut panel = dialog(&format!("Put a key in {}", form.profile), false);
                panel.push(Line::new());
                let on_key = form.focus == PutPart::Key;
                panel.add(
                    Line::text("Key", if on_key { Style::STRONG } else { Style::QUIET }),
                    Some(Click::Part(0)),
                    on_key,
                );
                let loose = self.loose_keys();
                let room = 6;
                let start = form.pick.saturating_sub(room - 1);
                for (index, key) in loose.iter().enumerate().skip(start).take(room) {
                    let chosen = index == form.pick;
                    let mut line = Line::new();
                    line.add(
                        if chosen { "● " } else { "○ " },
                        if chosen { Style::ACCENT } else { Style::QUIET },
                    );
                    line.add(
                        key.as_str(),
                        if chosen { Style::STRONG } else { Style::NONE },
                    );
                    panel.add(line, Some(Click::Option(index)), false);
                }
                panel.push(Line::new());
                let on_fills = form.focus == PutPart::Fills;
                panel.add(
                    Line::text(
                        "Fills the name",
                        if on_fills {
                            Style::STRONG
                        } else {
                            Style::QUIET
                        },
                    ),
                    Some(Click::Part(1)),
                    on_fills,
                );
                panel.add_field(
                    &form.fills.input,
                    false,
                    "like API_KEY",
                    on_fills,
                    Some(Click::Part(1)),
                );
                panel.push(hint_line(
                    form.fills.error.as_deref(),
                    &format!(
                        "With {} on, programs that read this name get the key.",
                        form.profile
                    ),
                ));
                panel.push(Line::new());
                panel.add_buttons(vec![
                    ("Cancel".into(), secondary(false), Click::Key(Key::Escape)),
                    (
                        "Put it in".into(),
                        primary(on_fills),
                        Click::Key(Key::Enter),
                    ),
                ]);
                panel
            }
            _ => return None,
        })
    }

    /// The hints for the page and its dialogs.
    pub(crate) fn profile_hints(&self) -> Option<Vec<(&'static str, &'static str, Option<Key>)>> {
        let ch = |c: char| Some(Key::Character(c));
        Some(match &self.mode {
            Mode::Profiles(cursor) => match self.profile_line(*cursor) {
                Some(ProfileLine::Profile(_)) => vec![
                    ("↑ ↓", "move", None),
                    ("⏎", "turn on", Some(Key::Enter)),
                    ("a", "put a key in", ch('a')),
                    ("r", "rename", ch('r')),
                    ("d", "delete", ch('d')),
                    ("n", "new", ch('n')),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
                Some(ProfileLine::Member { .. }) => vec![
                    ("↑ ↓", "move", None),
                    ("t", "take out", ch('t')),
                    ("a", "put a key in", ch('a')),
                    ("n", "new profile", ch('n')),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
                _ => vec![
                    ("↑ ↓", "move", None),
                    ("⏎", "new profile", Some(Key::Enter)),
                    ("esc", "back to keys", Some(Key::Escape)),
                ],
            },
            Mode::ProfileName(renaming, _) => vec![
                (
                    "⏎",
                    if renaming.is_some() { "rename" } else { "make" },
                    Some(Key::Enter),
                ),
                ("esc", "cancel", Some(Key::Escape)),
            ],
            Mode::DeleteProfile(..) => vec![
                ("← →", "choose", None),
                ("y", "delete", ch('y')),
                ("esc", "keep", Some(Key::Escape)),
            ],
            Mode::PutKey(_) => vec![
                ("↑ ↓", "choose a key", None),
                ("tab", "name", Some(Key::Tab)),
                ("⏎", "put it in", Some(Key::Enter)),
                ("esc", "cancel", Some(Key::Escape)),
            ],
            _ => return None,
        })
    }

    /// A click on the page or one of its dialogs; true when it did something.
    pub(crate) fn profile_click(&mut self, click: Click) -> bool {
        match (click, self.mode.clone()) {
            (Click::Option(index), Mode::Profiles(cursor)) => {
                if index == cursor {
                    self.profiles_key(cursor, Key::Enter);
                } else {
                    self.mode = Mode::Profiles(index);
                }
                true
            }
            (Click::Option(index), Mode::PutKey(mut form)) => {
                form.pick = index;
                form.focus = PutPart::Key;
                self.mode = Mode::PutKey(form);
                true
            }
            (Click::Part(part), Mode::PutKey(mut form)) => {
                form.focus = if part == 0 {
                    PutPart::Key
                } else {
                    PutPart::Fills
                };
                self.mode = Mode::PutKey(form);
                true
            }
            _ => false,
        }
    }
}
