use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use keynook_core::approval::duration_text;
use keynook_core::project::Project;
use keynook_core::settings::{CLIPBOARD_CHOICES, GRANT_CHOICES, Settings, UNTIL_REVOKED};
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};
use time::OffsetDateTime;

/// What the view needs from the program around it.
pub trait Host {
    fn keynook(&self) -> &Keynook;
    /// The project the view was opened in.
    fn project(&self) -> Option<Project>;
    /// The system's approval prompt for something a person does, like showing a value.
    fn confirm_person(&self, what: &str) -> Result<(), KeynookError>;
    fn copy(&self, value: &SecretValue, seconds: u64) -> Result<(), KeynookError>;
    /// A line to show when the view opens, such as a newer version being out.
    fn announcement(&self) -> Option<String> {
        None
    }
    /// Shares a key with every program, after the person agrees, or stops sharing it. Says
    /// what changed.
    fn share(&self, name: &KeyName, on: bool) -> Result<String, KeynookError> {
        let _ = (name, on);
        Err(KeynookError::new("Run keynook share in a terminal."))
    }
    /// A shared key was renamed or deleted: the old name leaves terminals and apps.
    fn shared_changed(&self, gone: &KeyName) {
        let _ = gone;
    }
    /// Writes the agent skill, as `keynook setup` does, and says for which agents.
    fn set_up_agents(&self) -> Result<String, KeynookError> {
        Err(KeynookError::new(
            "Run keynook setup to set up coding agents.",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    /// A name the project reads, and whether its key is there.
    Need {
        name: KeyName,
        key: KeyName,
        present: bool,
    },
    Key(KeyName),
    Blank,
    /// Where all keys would be when there are none to show.
    Empty,
}

impl Row {
    fn selectable(&self) -> bool {
        matches!(self, Row::Need { .. } | Row::Key(_))
    }

    /// The key this row acts on.
    pub fn key(&self) -> Option<&KeyName> {
        match self {
            Row::Need { key, .. } | Row::Key(key) => Some(key),
            _ => None,
        }
    }
}

/// What a click on part of the screen does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Selects this row of the list; a click on the selected row acts as enter.
    Row(usize),
    /// Presses this key, as a hint on the bottom line or in a panel says.
    Key(KeyCode),
    /// Picks this choice in the open panel.
    Choice(usize),
    /// Somewhere inside the open panel: nothing happens.
    Panel,
}

/// Where a click lands: one screen line, a run of columns, and what it does there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub y: usize,
    pub x: std::ops::Range<usize>,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    NewName,
    /// A value for `name`; for a new key, `share` says whether to share it once saved.
    Value {
        name: KeyName,
        new: bool,
        share: bool,
    },
    Rename(KeyName),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Search,
    Prompt {
        prompt: Prompt,
        text: String,
    },
    ConfirmDelete(KeyName),
    /// Share a key with every program (`share` true), or stop sharing it.
    ConfirmShare {
        name: KeyName,
        share: bool,
    },
    Settings {
        selected: usize,
    },
    /// The first time the view opens: what Keynook does and the first steps.
    Welcome {
        selected: usize,
    },
}

pub struct Screen {
    pub project: Option<Project>,
    pub rows: Vec<Row>,
    pub hints: HashMap<KeyName, String>,
    /// The keys shared with every program.
    pub shared: std::collections::BTreeSet<KeyName>,
    /// Where clicks land on the screen last drawn; `render` fills it.
    pub hits: Vec<Hit>,
    /// Where the mouse is, and the list row under it, for hover feedback.
    pub hover: Option<(usize, usize)>,
    pub hover_row: Option<usize>,
    /// The panel button the arrows lit, which enter presses.
    pub focus: Option<usize>,
    pub selected: usize,
    pub top: usize,
    pub search: String,
    pub mode: Mode,
    /// The one value on show, until the selection moves or tab is pressed again.
    /// Every value, while tab shows them; tab again, or escape, hides them.
    pub revealed: Option<HashMap<KeyName, SecretValue>>,
    pub message: Option<(String, bool)>,
    pub settings: Settings,
    pub access: String,
    /// The person confirmed once; showing and copying don't ask again in this view.
    unlocked: bool,
    pub quit: bool,
    pub help: bool,
    /// What setting up coding agents from the welcome said, once done.
    pub agents_set_up: Option<String>,
    /// What the secret store is called here, such as "Keychain".
    pub store_name: &'static str,
}

pub const SETTINGS_ROWS: usize = 4;
/// The welcome's choices: add a key, set up coding agents, go to the keys.
pub const WELCOME_ROWS: usize = 3;

impl Screen {
    pub fn new(host: &dyn Host) -> Self {
        let mut screen = Self {
            project: host.project(),
            rows: Vec::new(),
            hints: HashMap::new(),
            shared: Default::default(),
            hits: Vec::new(),
            hover: None,
            hover_row: None,
            focus: None,
            selected: 0,
            top: 0,
            search: String::new(),
            mode: Mode::Browse,
            revealed: None,
            message: None,
            settings: host.keynook().settings(),
            access: String::new(),
            unlocked: false,
            quit: false,
            help: false,
            agents_set_up: None,
            store_name: host.keynook().store_name,
        };
        screen.reload(host);
        if !host.keynook().welcomed() {
            screen.mode = Mode::Welcome { selected: 0 };
            // Greet once, however the person leaves the welcome.
            if let Err(error) = host.keynook().mark_welcomed() {
                screen.fail(error);
            }
        }
        if screen.message.is_none() {
            screen.message = host.announcement().map(|text| (text, false));
        }
        screen
    }

    /// Reads the keys, the project and the hints again, keeping the selection on the same key.
    pub fn reload(&mut self, host: &dyn Host) {
        let keynook = host.keynook();
        let current = self.selected_key().cloned();
        self.settings = keynook.settings();
        let keys = match keynook.keys() {
            Ok(keys) => keys,
            Err(error) => {
                self.message = Some((error.message, true));
                Vec::new()
            }
        };
        self.hints = keys
            .iter()
            .map(|key| {
                let hint = match keynook.value(key) {
                    Ok(Some(value)) => value.hint(),
                    Ok(None) => "gone".into(),
                    Err(_) => "can't read".into(),
                };
                (key.clone(), hint)
            })
            .collect();
        self.shared = keynook.shared_keys().load();
        let filter = self.search.to_uppercase();
        let matches = |name: &KeyName| filter.is_empty() || name.as_str().contains(&filter);
        let mut rows = Vec::new();
        self.access = access_text(keynook, self.project.as_ref(), &self.settings);
        if let Some(project) = &self.project
            && let Ok(plan) = keynook.plan(project)
        {
            let needs: Vec<Row> = plan
                .needs
                .iter()
                .filter(|n| n.present || n.need.looks_secret())
                .filter(|n| matches(&n.need.name))
                .map(|n| Row::Need {
                    name: n.need.name.clone(),
                    key: n.need.key.clone(),
                    present: n.present,
                })
                .collect();
            if !needs.is_empty() {
                rows.push(Row::Heading("Needed here".into()));
                rows.extend(needs);
                rows.push(Row::Blank);
            }
        }
        let all: Vec<Row> = keys
            .into_iter()
            .filter(|k| matches(k))
            .map(Row::Key)
            .collect();
        rows.push(Row::Heading("All keys".into()));
        if all.is_empty() {
            rows.push(Row::Empty);
        }
        rows.extend(all);
        self.rows = rows;
        // Values on show follow an add, a change, a rename or a delete.
        if self.revealed.is_some() {
            self.revealed = Some(self.read_values(host));
        }
        let selectable: Vec<usize> = self.selectable();
        self.selected = current
            .and_then(|key| {
                selectable
                    .iter()
                    .copied()
                    .find(|&i| self.rows[i].key() == Some(&key))
            })
            .or_else(|| selectable.first().copied())
            .unwrap_or(0);
    }

    fn selectable(&self) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|&i| self.rows[i].selectable())
            .collect()
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.get(self.selected).filter(|r| r.selectable())
    }

    pub fn selected_key(&self) -> Option<&KeyName> {
        self.selected_row().and_then(Row::key)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), false));
    }

    fn fail(&mut self, error: KeynookError) {
        self.message = Some((error.message, true));
    }

    fn step(&mut self, by: isize) {
        let selectable = self.selectable();
        let Some(position) = selectable.iter().position(|&i| i == self.selected) else {
            return;
        };
        let next = (position as isize + by).clamp(0, selectable.len() as isize - 1) as usize;
        self.selected = selectable[next];
    }

    /// A click or the scroll wheel, on the screen last drawn.
    pub fn mouse(&mut self, event: MouseEvent, host: &dyn Host) {
        let lists = matches!(
            self.mode,
            Mode::Browse | Mode::Search | Mode::Settings { .. } | Mode::Welcome { .. }
        );
        let at = (usize::from(event.column), usize::from(event.row));
        if matches!(event.kind, MouseEventKind::Moved | MouseEventKind::Down(_)) {
            self.hover = Some(at);
            self.hover_row = self.hit_at(at).and_then(|target| match target {
                Target::Row(index) => Some(index),
                _ => None,
            });
        }
        match event.kind {
            MouseEventKind::ScrollDown if lists => self.handle(KeyCode::Down.into(), host),
            MouseEventKind::ScrollUp if lists => self.handle(KeyCode::Up.into(), host),
            MouseEventKind::Down(MouseButton::Left) => {
                self.focus = None;
                match self.hit_at(at) {
                    Some(Target::Row(index)) if index == self.selected => {
                        if self.mode == Mode::Browse {
                            self.handle(KeyCode::Enter.into(), host);
                        }
                    }
                    Some(Target::Row(index)) => {
                        self.message = None;
                        self.selected = index;
                    }
                    Some(Target::Key(code)) => self.handle(code.into(), host),
                    Some(Target::Choice(choice)) => {
                        if let Mode::Settings { selected } | Mode::Welcome { selected } =
                            &mut self.mode
                        {
                            *selected = choice;
                        }
                        self.handle(KeyCode::Enter.into(), host);
                    }
                    Some(Target::Panel) => {}
                    // Outside a panel closes it, except one being typed in, so a stray click
                    // never loses what was typed.
                    None => {
                        if !matches!(self.mode, Mode::Browse | Mode::Search | Mode::Prompt { .. }) {
                            self.handle(KeyCode::Esc.into(), host);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn hit_at(&self, (x, y): (usize, usize)) -> Option<Target> {
        self.hits
            .iter()
            .find(|hit| hit.y == y && hit.x.contains(&x))
            .map(|hit| hit.target.clone())
    }

    /// Where to draw a hint as pressed: the one under the mouse, and the panel button the
    /// arrows lit. Each is a screen line and a run of columns.
    pub fn lit(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        let keys = self
            .hits
            .iter()
            .filter(|hit| matches!(hit.target, Target::Key(_)));
        let mut lit: Vec<_> = keys
            .clone()
            .filter(|hit| {
                self.hover
                    .is_some_and(|(x, y)| hit.y == y && hit.x.contains(&x))
            })
            .map(|hit| (hit.y, hit.x.clone()))
            .collect();
        if let Some(hit) = self.focus.and_then(|focus| keys.clone().nth(focus)) {
            lit.push((hit.y, hit.x.clone()));
        }
        lit
    }

    /// In a panel with buttons, the arrows light one and enter presses it, as a click does.
    fn buttons(&mut self, key: KeyEvent, host: &dyn Host) -> bool {
        if !matches!(
            self.mode,
            Mode::Prompt { .. } | Mode::ConfirmDelete(_) | Mode::ConfirmShare { .. }
        ) {
            return false;
        }
        let codes = crate::view::panel_key_codes(self);
        if codes.is_empty() {
            return false;
        }
        match key.code {
            KeyCode::Right | KeyCode::Down => {
                self.focus = Some(self.focus.map_or(0, |f| (f + 1) % codes.len()));
                true
            }
            KeyCode::Left | KeyCode::Up => {
                self.focus = Some(
                    self.focus
                        .map_or(codes.len() - 1, |f| (f + codes.len() - 1) % codes.len()),
                );
                true
            }
            KeyCode::Enter => match self.focus.take().and_then(|f| codes.get(f).copied()) {
                Some(code) => {
                    self.handle(code.into(), host);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    pub fn handle(&mut self, key: KeyEvent, host: &dyn Host) {
        if self.buttons(key, host) {
            return;
        }
        // Any other key ends the arrows' choice; the panel may change under it.
        if key.code != KeyCode::Tab {
            self.focus = None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if self.mode == Mode::Browse {
                self.quit = true;
            } else {
                self.mode = Mode::Browse;
            }
            return;
        }
        self.message = None;
        match self.mode.clone() {
            Mode::Browse => self.browse(key, host),
            Mode::Search => self.searching(key, host),
            Mode::Prompt { prompt, text } => self.prompting(key, prompt, text, host),
            Mode::ConfirmDelete(name) => {
                self.mode = Mode::Browse;
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    let was_shared = self.shared.contains(&name);
                    match host.keynook().remove(&name) {
                        Ok(_) => {
                            self.say(format!("Deleted {name}"));
                            if was_shared {
                                host.shared_changed(&name);
                            }
                        }
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::ConfirmShare { name, share } => {
                self.mode = Mode::Browse;
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    match host.share(&name, share) {
                        Ok(text) => self.say(text),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::Settings { selected } => self.settings_key(key, selected, host),
            Mode::Welcome { selected } => self.welcome_key(key, selected, host),
        }
    }

    fn welcome_key(&mut self, key: KeyEvent, selected: usize, host: &dyn Host) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
            KeyCode::Down | KeyCode::Char('j') => {
                self.mode = Mode::Welcome {
                    selected: (selected + 1).min(WELCOME_ROWS - 1),
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.mode = Mode::Welcome {
                    selected: selected.saturating_sub(1),
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => match selected {
                0 => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::NewName,
                        text: String::new(),
                    }
                }
                1 => match host.set_up_agents() {
                    Ok(text) => self.agents_set_up = Some(text),
                    Err(error) => self.fail(error),
                },
                _ => self.mode = Mode::Browse,
            },
            _ => {}
        }
    }

    fn browse(&mut self, key: KeyEvent, host: &dyn Host) {
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => {
                if !self.search.is_empty() {
                    self.search.clear();
                    self.reload(host);
                } else if self.revealed.take().is_none() {
                    self.quit = true;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Home | KeyCode::Char('g') => self.step(-10_000),
            KeyCode::End | KeyCode::Char('G') => self.step(10_000),
            KeyCode::Char('/') => self.mode = Mode::Search,
            KeyCode::Char('?') => self.help = !self.help,
            KeyCode::Char('s') => self.mode = Mode::Settings { selected: 0 },
            KeyCode::Char('a') => {
                self.mode = Mode::Prompt {
                    prompt: Prompt::NewName,
                    text: String::new(),
                }
            }
            KeyCode::Enter => match self.selected_row().cloned() {
                Some(Row::Need {
                    key,
                    present: false,
                    ..
                }) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name: key,
                            new: true,
                            share: false,
                        },
                        text: String::new(),
                    };
                }
                Some(_) => self.copy(host),
                None => {}
            },
            KeyCode::Char('e') => {
                if let Some(name) = self.selected_key().cloned() {
                    let new = !self.hints.contains_key(&name);
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new,
                            share: false,
                        },
                        text: String::new(),
                    };
                }
            }
            KeyCode::Char('r') => {
                if let Some(name) = self
                    .selected_key()
                    .cloned()
                    .filter(|n| self.hints.contains_key(n))
                {
                    self.mode = Mode::Prompt {
                        text: name.to_string(),
                        prompt: Prompt::Rename(name),
                    };
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(name) = self
                    .selected_key()
                    .cloned()
                    .filter(|n| self.hints.contains_key(n))
                {
                    self.mode = Mode::ConfirmDelete(name);
                }
            }
            KeyCode::Char('c') => self.copy(host),
            KeyCode::Char('w') => {
                if let Some(name) = self
                    .selected_key()
                    .cloned()
                    .filter(|n| self.hints.contains_key(n))
                {
                    let share = !self.shared.contains(&name);
                    self.mode = Mode::ConfirmShare { name, share };
                }
            }
            KeyCode::Tab => self.reveal(host),
            _ => {}
        }
    }

    fn unlock(&mut self, host: &dyn Host) -> bool {
        if self.unlocked {
            return true;
        }
        match host.confirm_person("show and copy values in Keynook") {
            Ok(()) => {
                self.unlocked = true;
                true
            }
            Err(error) => {
                self.fail(error);
                false
            }
        }
    }

    fn value_of_selected(&mut self, host: &dyn Host) -> Option<(KeyName, SecretValue)> {
        let name = self.selected_key().cloned()?;
        match host.keynook().value(&name) {
            Ok(Some(value)) => Some((name, value)),
            Ok(None) => {
                self.say(format!("There's no {name} yet; press e to add it"));
                None
            }
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }

    fn reveal(&mut self, host: &dyn Host) {
        if self.revealed.take().is_some() || self.hints.is_empty() || !self.unlock(host) {
            return;
        }
        self.revealed = Some(self.read_values(host));
    }

    /// Every stored value, read fresh; one that can't be read keeps its hint.
    fn read_values(&self, host: &dyn Host) -> HashMap<KeyName, SecretValue> {
        self.hints
            .keys()
            .filter_map(|name| match host.keynook().value(name) {
                Ok(Some(value)) => Some((name.clone(), value)),
                _ => None,
            })
            .collect()
    }

    fn copy(&mut self, host: &dyn Host) {
        if self
            .selected_key()
            .is_none_or(|n| !self.hints.contains_key(n))
            || !self.unlock(host)
        {
            return;
        }
        if let Some((name, value)) = self.value_of_selected(host) {
            let seconds = u64::from(self.settings.clipboard_seconds);
            match host.copy(&value, seconds) {
                Ok(()) => self.say(format!("Copied {name}; it clears in {seconds} seconds")),
                Err(error) => self.fail(error),
            }
        }
    }

    fn searching(&mut self, key: KeyEvent, host: &dyn Host) {
        match key.code {
            KeyCode::Esc => {
                self.search.clear();
                self.mode = Mode::Browse;
            }
            KeyCode::Enter => self.mode = Mode::Browse,
            // Moving picks among what's left, and keeps the search open.
            KeyCode::Down => return self.step(1),
            KeyCode::Up => return self.step(-1),
            KeyCode::Backspace => {
                self.search.pop();
            }
            KeyCode::Char(c) if c.is_ascii_alphanumeric() || c == '_' => self.search.push(c),
            _ => return,
        }
        self.reload(host);
    }

    fn prompting(&mut self, key: KeyEvent, mut prompt: Prompt, mut text: String, host: &dyn Host) {
        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::Browse;
                return;
            }
            // A new key can be shared as it's saved.
            KeyCode::Tab => {
                if let Prompt::Value {
                    new: true, share, ..
                } = &mut prompt
                {
                    *share = !*share;
                }
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) if !c.is_control() => {
                let c = if matches!(prompt, Prompt::Value { .. }) {
                    c
                } else {
                    c.to_ascii_uppercase()
                };
                text.push(c);
            }
            KeyCode::Enter => {
                self.mode = Mode::Browse;
                self.finish(prompt, text, host);
                return;
            }
            _ => {}
        }
        self.mode = Mode::Prompt { prompt, text };
    }

    fn finish(&mut self, prompt: Prompt, text: String, host: &dyn Host) {
        let keynook = host.keynook();
        match prompt {
            Prompt::NewName => match KeyName::new(text.trim()) {
                Ok(name) if self.hints.contains_key(&name) => {
                    self.say(format!("{name} is already here; press e to change it"))
                }
                Ok(name) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: true,
                            share: false,
                        },
                        text: String::new(),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::Value { name, new, share } => match SecretValue::new(text.trim()) {
                Ok(value) => match keynook.add(&name, &value, !new) {
                    Ok(()) => {
                        self.say(if new {
                            format!("Added {name}")
                        } else {
                            format!("Saved {name}")
                        });
                        if new && share {
                            match host.share(&name, true) {
                                Ok(_) => self.say(format!(
                                    "Added {name} and shared it; new terminals and apps get it"
                                )),
                                Err(error) => self.fail(error),
                            }
                        }
                        self.reload(host);
                        self.select(&name);
                    }
                    Err(error) => self.fail(error),
                },
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::Rename(old) => match KeyName::new(text.trim()) {
                Ok(new) if new == old => {}
                Ok(new) => match keynook.rename(&old, &new) {
                    Ok(()) => {
                        if self.shared.contains(&old) {
                            host.shared_changed(&old);
                        }
                        self.say(format!("Renamed {old} to {new}"));
                        self.reload(host);
                        self.select(&new);
                    }
                    Err(error) => self.fail(error),
                },
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
        }
    }

    fn select(&mut self, name: &KeyName) {
        if let Some(index) = self.rows.iter().rposition(|r| r.key() == Some(name)) {
            self.selected = index;
        }
    }

    fn settings_key(&mut self, key: KeyEvent, selected: usize, host: &dyn Host) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('s') => {
                self.mode = Mode::Browse;
                self.reload(host);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.mode = Mode::Settings {
                    selected: (selected + 1).min(SETTINGS_ROWS - 1),
                };
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.mode = Mode::Settings {
                    selected: selected.saturating_sub(1),
                };
            }
            KeyCode::Enter
            | KeyCode::Char(' ')
            | KeyCode::Right
            | KeyCode::Left
            | KeyCode::Char('l')
            | KeyCode::Char('h') => {
                let back = matches!(key.code, KeyCode::Left | KeyCode::Char('h'));
                let mut settings = self.settings.clone();
                match selected {
                    0 => {
                        if settings.approval
                            && let Err(error) = host.confirm_person("turn approval off")
                        {
                            self.fail(error);
                            return;
                        }
                        settings.approval = !settings.approval;
                    }
                    1 => {
                        let minutes = cycle(&GRANT_CHOICES, settings.grant_minutes, back);
                        if minutes == UNTIL_REVOKED
                            && let Err(error) =
                                host.confirm_person("keep each approval until you revoke it")
                        {
                            self.fail(error);
                            return;
                        }
                        settings.grant_minutes = minutes;
                    }
                    2 => {
                        if settings.mask
                            && let Err(error) = host.confirm_person("show values in command output")
                        {
                            self.fail(error);
                            return;
                        }
                        settings.mask = !settings.mask;
                    }
                    _ => {
                        settings.clipboard_seconds =
                            cycle(&CLIPBOARD_CHOICES, settings.clipboard_seconds, back)
                    }
                }
                match host.keynook().settings_file().save(&settings) {
                    Ok(()) => self.settings = settings,
                    Err(error) => self.fail(error),
                }
            }
            _ => {}
        }
    }

    /// The settings as label and value, in order.
    pub fn settings_rows(&self) -> [(&'static str, String); SETTINGS_ROWS] {
        let on = |b: bool| if b { "on".to_owned() } else { "off".to_owned() };
        [
            (
                "Ask before a project reads its keys",
                on(self.settings.approval),
            ),
            (
                "One approval lasts",
                duration_text(self.settings.grant_minutes),
            ),
            ("Hide values in command output", on(self.settings.mask)),
            (
                "Clear the clipboard after",
                format!("{} seconds", self.settings.clipboard_seconds),
            ),
        ]
    }
}

fn cycle(choices: &[u32], current: u32, back: bool) -> u32 {
    let position = choices.iter().position(|&c| c == current);
    match (position, back) {
        (Some(i), false) => choices[(i + 1) % choices.len()],
        (Some(i), true) => choices[(i + choices.len() - 1) % choices.len()],
        (None, _) => choices[0],
    }
}

fn access_text(keynook: &Keynook, project: Option<&Project>, settings: &Settings) -> String {
    if !settings.approval {
        return "approval off".into();
    }
    let Some(project) = project else {
        return String::new();
    };
    let now = OffsetDateTime::now_utc();
    match keynook.grants().active(&project.id, now) {
        Some(until) if keynook_core::approval::is_until_revoked(until, now) => {
            "approved until revoked".into()
        }
        Some(until) => format!(
            "approved · {} min left",
            ((until - now).whole_seconds() + 59) / 60
        ),
        None => "asks before running".into(),
    }
}
