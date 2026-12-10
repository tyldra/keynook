use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use keynook_core::approval::duration_text;
use keynook_core::project::{EnvName, Project, ProjectId};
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
    /// A shared key changed: terminals and apps opened from now on get the new value, and a
    /// renamed or deleted key's old name (`gone`) leaves them.
    fn shared_changed(&self, gone: Option<&KeyName>) {
        let _ = gone;
    }
    /// Writes the agent skill, as `keynook setup` does, and says for which agents.
    fn set_up_agents(&self) -> Result<String, KeynookError> {
        Err(KeynookError::new(
            "Run keynook setup to set up coding agents.",
        ))
    }
    /// A project started or stopped loading its keys in shells: the shell block follows.
    fn shells_changed(&self) {}
    /// Looks for a newer version now, and says what it found.
    fn check_updates(&self) -> Result<String, KeynookError> {
        Err(KeynookError::new("Run keynook update in a terminal."))
    }
    /// Uninstalls Keynook once the view has closed, after an encrypted backup: its
    /// passphrase is typed in the terminal.
    fn uninstall(&self) -> Result<(), KeynookError> {
        Err(KeynookError::new("Run keynook uninstall in a terminal."))
    }
    /// Makes an encrypted backup once the view has closed, for the same reason.
    fn backup(&self) -> Result<(), KeynookError> {
        Err(KeynookError::new("Run keynook backup in a terminal."))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Heading(String),
    /// A name the project reads, and whether its key is there. `profile` names the
    /// project profile that holds its value, when one does.
    Need {
        name: KeyName,
        key: KeyName,
        present: bool,
        environment: Option<EnvName>,
    },
    Key(KeyName),
    Blank,
    /// Where all keys would be when there are none to show.
    Empty,
    /// A project on the Profiles page, and its folder as people write it.
    Project {
        project: Project,
        folder: String,
    },
    /// One of its profiles: how many values it holds, and whether the project uses it now.
    Profile {
        place: Place,
        keys: usize,
        current: bool,
    },
    /// A value a profile holds, and its hint.
    ProfileKey {
        place: Place,
        name: KeyName,
        hint: String,
    },
    /// A line of help in the list, such as how to make the first profile.
    Note(String),
}

impl Row {
    pub fn selectable(&self) -> bool {
        matches!(
            self,
            Row::Need { .. } | Row::Key(_) | Row::Profile { .. } | Row::ProfileKey { .. }
        )
    }

    /// Whether `other` stands for the same thing, to find it again after a reload.
    fn same(&self, other: &Row) -> bool {
        match (self, other) {
            (Row::Profile { place: a, .. }, Row::Profile { place: b, .. }) => a == b,
            (
                Row::ProfileKey {
                    place: a, name: x, ..
                },
                Row::ProfileKey {
                    place: b, name: y, ..
                },
            ) => a == b && x == y,
            _ => self.key().is_some() && self.key() == other.key(),
        }
    }

    /// The profile this row belongs to, on the Profiles page.
    pub fn place(&self) -> Option<&Place> {
        match self {
            Row::Profile { place, .. } | Row::ProfileKey { place, .. } => Some(place),
            _ => None,
        }
    }

    /// The key this row acts on.
    pub fn key(&self) -> Option<&KeyName> {
        match self {
            Row::Need { key, .. } | Row::Key(key) => Some(key),
            _ => None,
        }
    }
}

/// One profile of one project: where a value lives that isn't one of your own keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub project: Project,
    pub profile: EnvName,
}

/// What the list shows: your keys and the project's needs, or every project's profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Keys,
    Profiles,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    /// A new key's name, and where it will go: shared, private, or a profile.
    NewName {
        share: bool,
        place: Option<Place>,
    },
    /// A value for `name`; for a new key, `share` says whether to share it once saved, which
    /// it is unless the person keeps it private. With `place`, the value goes into that
    /// profile instead of your own keys.
    Value {
        name: KeyName,
        new: bool,
        share: bool,
        place: Option<Place>,
    },
    Rename(KeyName),
    /// The name of a new profile for a project.
    NewProfile(Project),
    /// The name of a new value for a profile.
    NewProfileKey(Place),
    /// A new name for a value in a profile.
    RenameProfileKey(Place, KeyName),
    /// A new name for a profile.
    RenameProfile(Place),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Search,
    Prompt {
        prompt: Prompt,
        text: String,
    },
    /// Delete a key, or with a profile, its value there.
    ConfirmDelete(KeyName, Option<Place>),
    ConfirmUninstall,
    /// Delete a profile and every value in it, how many it holds.
    ConfirmRemoveProfile(Place, usize),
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

/// How many frames a shake lasts; the terminal draws one about every 35 ms.
pub const SHAKE_FRAMES: u8 = 6;

pub struct Screen {
    pub project: Option<Project>,
    pub rows: Vec<Row>,
    pub hints: HashMap<KeyName, String>,
    /// The keys shared with every program.
    pub shared: std::collections::BTreeSet<KeyName>,
    /// Where the selected row sits on the screen last drawn, a line and its columns, for
    /// the soft bar under it; `render` sets it.
    pub bar: Option<(usize, std::ops::Range<usize>)>,
    /// Frames left of the open panel's shake, after a key it doesn't take.
    pub shake: u8,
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
    /// The project's profile in use, and all of them.
    pub environment: Option<EnvName>,
    pub environments: Vec<EnvName>,
    /// Hints for the values the profile in use holds, by name.
    pub environment_hints: HashMap<KeyName, String>,
    /// Those values while tab shows values.
    pub revealed_environment: HashMap<KeyName, SecretValue>,
    /// Every profile value on the Profiles page while tab shows values.
    pub revealed_profiles: HashMap<(ProjectId, EnvName, KeyName), SecretValue>,
    /// Whether shells inside the project load its keys.
    pub shell: bool,
    pub page: Page,
}

/// Approval, its length, masking, the clipboard, shells in this project, updates, a backup,
/// uninstall.
pub const SETTINGS_ROWS: usize = 8;
/// The welcome's choices: add a key, set up coding agents, go to the keys.
pub const WELCOME_ROWS: usize = 3;

impl Screen {
    pub fn new(host: &dyn Host) -> Self {
        let mut screen = Self {
            project: host.project(),
            rows: Vec::new(),
            hints: HashMap::new(),
            shared: Default::default(),
            bar: None,
            shake: 0,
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
            environment: None,
            environments: Vec::new(),
            environment_hints: HashMap::new(),
            revealed_environment: HashMap::new(),
            revealed_profiles: HashMap::new(),
            shell: false,
            page: Page::Keys,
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
        let current = self.selected_row().cloned();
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
        self.environment = None;
        self.environments.clear();
        self.environment_hints.clear();
        self.shell = false;
        if let Some(project) = &self.project
            && let Ok(plan) = keynook.plan(project)
        {
            self.environment = plan.environment.clone();
            self.environments = plan.entry.environments.iter().cloned().collect();
            self.shell = plan.entry.shell;
            if let Some(environment) = &plan.environment {
                for state in plan.needs.iter().filter(|n| n.in_environment) {
                    let hint =
                        match keynook.environment_value(project, environment, &state.need.name) {
                            Ok(Some(value)) => value.hint(),
                            Ok(None) => "gone".into(),
                            Err(_) => "can't read".into(),
                        };
                    self.environment_hints.insert(state.need.name.clone(), hint);
                }
            }
            let needs: Vec<Row> = plan
                .needs
                .iter()
                .filter(|n| n.present || n.need.looks_secret())
                .filter(|n| matches(&n.need.name))
                .map(|n| Row::Need {
                    name: n.need.name.clone(),
                    key: n.need.key.clone(),
                    present: n.present,
                    environment: n.in_environment.then(|| plan.environment.clone()).flatten(),
                })
                .collect();
            if !needs.is_empty() && self.page == Page::Keys {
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
        match self.page {
            Page::Keys => {
                rows.push(Row::Heading("All keys".into()));
                if all.is_empty() {
                    rows.push(Row::Empty);
                }
                rows.extend(all);
            }
            Page::Profiles => rows = self.profile_rows(keynook),
        }
        self.rows = rows;
        // Values on show follow an add, a change, a rename or a delete.
        if self.revealed.is_some() {
            self.revealed = Some(self.read_values(host));
            self.revealed_environment = self.read_environment_values(host);
            self.revealed_profiles = self.read_profile_values(host);
        }
        let selectable: Vec<usize> = self.selectable();
        self.selected = current
            .and_then(|row| {
                selectable
                    .iter()
                    .copied()
                    .find(|&i| self.rows[i].same(&row))
            })
            .or_else(|| selectable.first().copied())
            .unwrap_or(0);
    }

    /// The Profiles page: the project here first, then every other project with a profile,
    /// each with its profiles and the values they hold.
    fn profile_rows(&self, keynook: &Keynook) -> Vec<Row> {
        let projects = match keynook.profile_projects(self.project.as_ref()) {
            Ok(projects) => projects,
            Err(error) => return vec![Row::Note(error.message)],
        };
        if projects.is_empty() {
            return vec![Row::Note(
                "No project has profiles yet. Open Keynook in one and press n to make one.".into(),
            )];
        }
        let home = &keynook.environment.home;
        let mut rows = Vec::new();
        for (project, entry) in projects {
            if !rows.is_empty() {
                rows.push(Row::Blank);
            }
            let folder = match project.root.strip_prefix(home) {
                Ok(inside) => format!("~/{}", inside.display()),
                Err(_) => project.root.display().to_string(),
            };
            rows.push(Row::Project {
                project: project.clone(),
                folder,
            });
            if entry.environments.is_empty() {
                rows.push(Row::Note(
                    "No profiles yet. Press n to make one, such as dev, qa or prod.".into(),
                ));
                continue;
            }
            let current = entry.current_environment();
            for profile in &entry.environments {
                let place = Place {
                    project: project.clone(),
                    profile: profile.clone(),
                };
                let names = keynook.environment_keys(&project, profile);
                rows.push(Row::Profile {
                    place: place.clone(),
                    keys: names.as_ref().map_or(0, Vec::len),
                    current: current.as_ref() == Some(profile),
                });
                let names = match names {
                    Ok(names) => names,
                    Err(error) => {
                        rows.push(Row::Note(error.message));
                        continue;
                    }
                };
                for name in names {
                    let hint = match keynook.environment_value(&project, profile, &name) {
                        Ok(Some(value)) => value.hint(),
                        Ok(None) => "gone".into(),
                        Err(_) => "can't read".into(),
                    };
                    rows.push(Row::ProfileKey {
                        place: place.clone(),
                        name,
                        hint,
                    });
                }
            }
        }
        rows
    }

    /// Shows the Profiles page, on the profile the project here uses.
    fn open_profiles(&mut self, host: &dyn Host) {
        self.page = Page::Profiles;
        self.top = 0;
        self.reload(host);
        let here = self.project.as_ref();
        if let Some(index) = self.rows.iter().position(|row| {
            matches!(row, Row::Profile { place, current: true, .. } if Some(&place.project) == here)
        }) {
            self.selected = index;
        }
    }

    /// Back to your keys and what the project needs.
    fn close_profiles(&mut self, host: &dyn Host) {
        self.page = Page::Keys;
        self.top = 0;
        self.selected = 0;
        self.reload(host);
    }

    fn select_row(&mut self, row: &Row) {
        if let Some(index) = self.rows.iter().position(|r| r.same(row)) {
            self.selected = index;
        }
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

    pub fn handle(&mut self, key: KeyEvent, host: &dyn Host) {
        self.shake = 0;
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
            Mode::ConfirmDelete(name, Some(place)) => {
                if self.answer(key) {
                    match host.keynook().remove_from_environment(
                        &place.project,
                        &place.profile,
                        &name,
                    ) {
                        Ok(_) => self.say(format!("Deleted {name} from {}", place.profile)),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::ConfirmUninstall => {
                if self.answer(key) {
                    match host.uninstall() {
                        Ok(()) => self.quit = true,
                        Err(error) => self.fail(error),
                    }
                }
            }
            Mode::ConfirmDelete(name, None) => {
                if self.answer(key) {
                    let was_shared = self.shared.contains(&name);
                    match host.keynook().remove(&name) {
                        Ok(_) => {
                            self.say(format!("Deleted {name}"));
                            if was_shared {
                                host.shared_changed(Some(&name));
                            }
                        }
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::ConfirmShare { name, share } => {
                if self.answer(key) {
                    match host.share(&name, share) {
                        Ok(text) => self.say(text),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::Settings { selected } => self.settings_key(key, selected, host),
            Mode::ConfirmRemoveProfile(place, _) => {
                if self.answer(key) {
                    match host
                        .keynook()
                        .remove_environment(&place.project, &place.profile)
                    {
                        Ok(gone) => self.say(format!(
                            "Deleted {} and its {gone} values; your own keys stay",
                            place.profile
                        )),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::Welcome { selected } => self.welcome_key(key, selected, host),
        }
    }

    /// A yes-or-no panel takes only `y` and esc, which close it; any other key, enter
    /// included, shakes it and leaves it open. True for yes.
    fn answer(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('y' | 'Y') => {
                self.mode = Mode::Browse;
                true
            }
            KeyCode::Esc => {
                self.mode = Mode::Browse;
                false
            }
            _ => {
                self.shake = SHAKE_FRAMES;
                false
            }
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
                        prompt: Prompt::NewName {
                            share: true,
                            place: None,
                        },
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
        if self.page == Page::Profiles {
            return self.profiles_page(key, host);
        }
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
                    prompt: Prompt::NewName {
                        share: true,
                        place: None,
                    },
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
                            share: true,
                            place: None,
                        },
                        text: String::new(),
                    };
                }
                Some(_) => self.copy(host),
                None => {}
            },
            KeyCode::Char('e') => {
                if let Some((name, place)) = self.selected_profile_value() {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: false,
                            share: false,
                            place: Some(place),
                        },
                        text: String::new(),
                    };
                } else if let Some(name) = self.selected_key().cloned() {
                    let new = !self.hints.contains_key(&name);
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new,
                            share: new,
                            place: None,
                        },
                        text: String::new(),
                    };
                }
            }
            KeyCode::Char('p') => self.open_profiles(host),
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
                if let Some((name, place)) = self.selected_profile_value() {
                    self.mode = Mode::ConfirmDelete(name, Some(place));
                } else if let Some(name) = self
                    .selected_key()
                    .cloned()
                    .filter(|n| self.hints.contains_key(n))
                {
                    self.mode = Mode::ConfirmDelete(name, None);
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

    /// The selected value when it comes from a profile, on either page, and where it lives.
    fn selected_profile_value(&self) -> Option<(KeyName, Place)> {
        match self.selected_row()? {
            Row::Need {
                name,
                environment: Some(profile),
                ..
            } => Some((
                name.clone(),
                Place {
                    project: self.project.clone()?,
                    profile: profile.clone(),
                },
            )),
            Row::ProfileKey { place, name, .. } => Some((name.clone(), place.clone())),
            _ => None,
        }
    }

    /// Keys on the Profiles page. Each acts on the selected profile, or on the profile the
    /// selected value is in.
    fn profiles_page(&mut self, key: KeyEvent, host: &dyn Host) {
        let row = self.selected_row().cloned();
        let place = row.as_ref().and_then(Row::place).cloned();
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Esc => {
                if self.revealed.take().is_none() {
                    self.close_profiles(host);
                }
            }
            KeyCode::Char('p') => self.close_profiles(host),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Home | KeyCode::Char('g') => self.step(-10_000),
            KeyCode::End | KeyCode::Char('G') => self.step(10_000),
            KeyCode::Char('?') => self.help = !self.help,
            KeyCode::Char('s') => self.mode = Mode::Settings { selected: 0 },
            KeyCode::Tab => self.reveal(host),
            KeyCode::Char('n') => match place.map(|p| p.project).or_else(|| self.project.clone()) {
                Some(project) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::NewProfile(project),
                        text: String::new(),
                    }
                }
                None => self.say("Open Keynook in a project to make its first profile"),
            },
            KeyCode::Char('a') => match place {
                Some(place) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::NewProfileKey(place),
                        text: String::new(),
                    }
                }
                None => self.say("Make a profile first: press n"),
            },
            KeyCode::Enter => match row {
                Some(Row::Profile {
                    place,
                    current: false,
                    ..
                }) => self.use_profile(&place, host),
                Some(Row::Profile { place, .. }) => self.say(format!(
                    "{} uses {} already",
                    place.project.name(),
                    place.profile
                )),
                Some(Row::ProfileKey { .. }) => self.copy(host),
                _ => {}
            },
            KeyCode::Char('c') => self.copy(host),
            KeyCode::Char('r') => match row {
                Some(Row::ProfileKey { place, name, .. }) => {
                    self.mode = Mode::Prompt {
                        text: name.to_string(),
                        prompt: Prompt::RenameProfileKey(place, name),
                    }
                }
                Some(Row::Profile { place, .. }) => {
                    self.mode = Mode::Prompt {
                        text: place.profile.to_string(),
                        prompt: Prompt::RenameProfile(place),
                    }
                }
                _ => {}
            },
            KeyCode::Char('e') => {
                if let Some(Row::ProfileKey { place, name, .. }) = row {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: false,
                            share: false,
                            place: Some(place),
                        },
                        text: String::new(),
                    };
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => match row {
                Some(Row::ProfileKey { place, name, .. }) => {
                    self.mode = Mode::ConfirmDelete(name, Some(place))
                }
                Some(Row::Profile { place, keys, .. }) => {
                    self.mode = Mode::ConfirmRemoveProfile(place, keys)
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Makes `place` the profile its project's commands and shells use.
    fn use_profile(&mut self, place: &Place, host: &dyn Host) {
        let (project, profile) = (place.project.name(), &place.profile);
        match host
            .keynook()
            .switch_environment(&place.project, &place.profile)
        {
            Ok(()) => {
                self.say(if profile.is_protected() {
                    format!(
                        "{project} uses {profile} now; its keys go out only after you approve, each time"
                    )
                } else {
                    format!("{project} uses {profile} now")
                });
                self.reload(host);
            }
            Err(error) => self.fail(error),
        }
    }

    /// The profiles of `project` the Profiles page lists, in order.
    pub fn profiles_of(&self, project: &Project) -> Vec<&EnvName> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::Profile { place, .. } if place.project == *project => Some(&place.profile),
                _ => None,
            })
            .collect()
    }

    /// The profile after `place` in its project, or before it with `back`, round again.
    fn next_profile(&self, place: &Place, back: bool) -> Place {
        let profiles = self.profiles_of(&place.project);
        let Some(at) = profiles.iter().position(|p| **p == place.profile) else {
            return place.clone();
        };
        let count = profiles.len();
        let next = if back {
            (at + count - 1) % count
        } else {
            (at + 1) % count
        };
        Place {
            project: place.project.clone(),
            profile: profiles[next].clone(),
        }
    }

    /// Where a new key can go, in the order tab moves through them: your own key shared,
    /// then private, then each profile of the project (dev, qa and prod always offered).
    pub fn places(&self) -> Vec<(bool, Option<EnvName>)> {
        let mut places = vec![(true, None), (false, None)];
        if self.project.is_some() {
            let mut profiles: Vec<EnvName> = self.environments.clone();
            for name in ["dev", "qa", "prod"] {
                if let Ok(name) = EnvName::new(name)
                    && !profiles.contains(&name)
                {
                    profiles.push(name);
                }
            }
            places.extend(profiles.into_iter().map(|p| (false, Some(p))));
        }
        places
    }

    /// The place after (or with `back`, before) the one given, round again.
    pub fn next_place(
        &self,
        share: bool,
        environment: Option<&EnvName>,
        back: bool,
    ) -> (bool, Option<EnvName>) {
        let places = self.places();
        let at = places
            .iter()
            .position(|(s, p)| *s == share && p.as_ref() == environment)
            .unwrap_or(0);
        let count = places.len();
        let next = if back {
            (at + count - 1) % count
        } else {
            (at + 1) % count
        };
        places[next].clone()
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
        if let Some((name, place)) = self.selected_profile_value() {
            return match host
                .keynook()
                .environment_value(&place.project, &place.profile, &name)
            {
                Ok(Some(value)) => Some((name, value)),
                Ok(None) => None,
                Err(error) => {
                    self.fail(error);
                    None
                }
            };
        }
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
        let nothing = self.hints.is_empty()
            && !self
                .rows
                .iter()
                .any(|row| matches!(row, Row::ProfileKey { .. }));
        if self.revealed.take().is_some() || nothing || !self.unlock(host) {
            return;
        }
        self.revealed = Some(self.read_values(host));
        self.revealed_environment = self.read_environment_values(host);
        self.revealed_profiles = self.read_profile_values(host);
    }

    /// The values the Profiles page lists, read fresh.
    fn read_profile_values(
        &self,
        host: &dyn Host,
    ) -> HashMap<(ProjectId, EnvName, KeyName), SecretValue> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::ProfileKey { place, name, .. } => host
                    .keynook()
                    .environment_value(&place.project, &place.profile, name)
                    .ok()
                    .flatten()
                    .map(|value| {
                        (
                            (
                                place.project.id.clone(),
                                place.profile.clone(),
                                name.clone(),
                            ),
                            value,
                        )
                    }),
                _ => None,
            })
            .collect()
    }

    /// The profile in use's values, read fresh.
    fn read_environment_values(&self, host: &dyn Host) -> HashMap<KeyName, SecretValue> {
        let (Some(project), Some(environment)) = (&self.project, &self.environment) else {
            return HashMap::new();
        };
        self.environment_hints
            .keys()
            .filter_map(
                |name| match host.keynook().environment_value(project, environment, name) {
                    Ok(Some(value)) => Some((name.clone(), value)),
                    _ => None,
                },
            )
            .collect()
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
        let in_environment = self.selected_profile_value().is_some();
        if (!in_environment
            && self
                .selected_key()
                .is_none_or(|n| !self.hints.contains_key(n)))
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
            // On the Profiles page, tab picks which of the project's profiles a new key goes
            // in, and shift-tab goes back.
            KeyCode::Tab | KeyCode::BackTab if self.page == Page::Profiles => {
                if let Prompt::NewProfileKey(place)
                | Prompt::Value {
                    new: true,
                    place: Some(place),
                    ..
                } = &mut prompt
                {
                    *place = self.next_profile(place, key.code == KeyCode::BackTab);
                }
            }
            // A new key is shared as it's saved; tab keeps it private, or puts it in one of
            // the project's profiles, and shift-tab goes back.
            KeyCode::Tab | KeyCode::BackTab => {
                if let Prompt::NewName { share, place }
                | Prompt::Value {
                    new: true,
                    share,
                    place,
                    ..
                } = &mut prompt
                {
                    let (next_share, next) = self.next_place(
                        *share,
                        place.as_ref().map(|p| &p.profile),
                        key.code == KeyCode::BackTab,
                    );
                    *share = next_share;
                    *place = next.and_then(|profile| {
                        self.project
                            .clone()
                            .map(|project| Place { project, profile })
                    });
                }
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) if !c.is_control() => {
                let c = match prompt {
                    Prompt::Value { .. } => c,
                    Prompt::NewProfile(_) | Prompt::RenameProfile(_) => c.to_ascii_lowercase(),
                    _ => c.to_ascii_uppercase(),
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
            Prompt::NewProfile(project) => match EnvName::new(&text) {
                Ok(profile) => {
                    match keynook.create_environment(&project, &profile) {
                        Ok(true) => self.say(format!("Made {profile}; press a to put keys in it")),
                        Ok(false) => self.say(format!("{} already has {profile}", project.name())),
                        Err(error) => return self.fail(error),
                    }
                    if self.page == Page::Keys {
                        self.open_profiles(host);
                    } else {
                        self.reload(host);
                    }
                    self.select_row(&Row::Profile {
                        place: Place { project, profile },
                        keys: 0,
                        current: false,
                    });
                }
                Err(error) => self.fail(error),
            },
            Prompt::NewProfileKey(place) => match KeyName::new(text.trim()) {
                Ok(name)
                    if self.rows.iter().any(|row| {
                        matches!(row, Row::ProfileKey { place: p, name: n, .. } if *p == place && *n == name)
                    }) =>
                {
                    self.say(format!(
                        "{name} is already in {}; press e to change it",
                        place.profile
                    ))
                }
                Ok(name) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: true,
                            share: false,
                            place: Some(place),
                        },
                        text: String::new(),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::NewName { share, place } => match KeyName::new(text.trim()) {
                Ok(name) if place.is_none() && self.hints.contains_key(&name) => {
                    self.say(format!("{name} is already here; press e to change it"))
                }
                Ok(name) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: true,
                            share,
                            place,
                        },
                        text: String::new(),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::RenameProfileKey(place, old) => match KeyName::new(text.trim()) {
                Ok(new) if new == old => {}
                Ok(new) => {
                    match keynook.rename_in_environment(&place.project, &place.profile, &old, &new)
                    {
                        Ok(()) => {
                            self.say(format!("Renamed {old} to {new} in {}", place.profile));
                            self.reload(host);
                            self.select_row(&Row::ProfileKey {
                                place,
                                name: new,
                                hint: String::new(),
                            });
                        }
                        Err(error) => self.fail(error),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::RenameProfile(place) => match EnvName::new(text.trim()) {
                Ok(new) if new == place.profile => {}
                Ok(new) => match keynook.rename_environment(&place.project, &place.profile, &new) {
                    Ok(()) => {
                        self.say(format!("Renamed {} to {new}", place.profile));
                        self.reload(host);
                        self.select_row(&Row::Profile {
                            place: Place {
                                project: place.project,
                                profile: new,
                            },
                            keys: 0,
                            current: false,
                        });
                    }
                    Err(error) => self.fail(error),
                },
                Err(error) => self.fail(error),
            },
            Prompt::Value {
                name,
                new,
                place: Some(place),
                ..
            } => match SecretValue::new(text.trim()) {
                Ok(value) => {
                    match keynook.add_to_environment(
                        &place.project,
                        &place.profile,
                        &name,
                        &value,
                        !new,
                    ) {
                        Ok(()) => {
                            self.say(format!(
                                "Saved {name} in {} {}",
                                place.project.name(),
                                place.profile
                            ));
                            self.reload(host);
                            self.select_row(&Row::ProfileKey {
                                place,
                                name,
                                hint: String::new(),
                            });
                        }
                        Err(error) => self.fail(error),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::Value {
                name, new, share, ..
            } => match SecretValue::new(text.trim()) {
                Ok(value) => match keynook.add(&name, &value, !new) {
                    Ok(()) => {
                        self.say(if new {
                            format!("Added {name}")
                        } else {
                            format!("Saved {name}")
                        });
                        if !new && self.shared.contains(&name) {
                            host.shared_changed(None);
                        }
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
                            host.shared_changed(Some(&old));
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
                    3 => {
                        settings.clipboard_seconds =
                            cycle(&CLIPBOARD_CHOICES, settings.clipboard_seconds, back)
                    }
                    4 => return self.toggle_shell(host),
                    5 => {
                        match host.check_updates() {
                            Ok(text) => self.say(text),
                            Err(error) => self.fail(error),
                        }
                        return;
                    }
                    6 => {
                        match host.backup() {
                            Ok(()) => self.quit = true,
                            Err(error) => self.fail(error),
                        }
                        return;
                    }
                    _ => {
                        self.mode = Mode::ConfirmUninstall;
                        return;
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

    /// Turns loading the project's keys in its shells on or off; on asks the person first.
    fn toggle_shell(&mut self, host: &dyn Host) {
        let Some(project) = self.project.clone() else {
            self.say("Open Keynook in a project to load its keys in its shells");
            return;
        };
        let on = !self.shell;
        if on
            && let Err(error) =
                host.confirm_person(&format!("load {}'s keys in its shells", project.name()))
        {
            self.fail(error);
            return;
        }
        match host.keynook().set_shell(&project, on) {
            Ok(()) => {
                host.shells_changed();
                self.shell = on;
                self.say(if on {
                    format!("New shells in {} load its keys", project.name())
                } else {
                    format!("Shells in {} no longer load its keys", project.name())
                });
            }
            Err(error) => self.fail(error),
        }
    }

    /// The settings as label and value, in order.
    pub fn settings_rows(&self) -> [(&'static str, String); SETTINGS_ROWS] {
        let on = |b: bool| if b { "on".to_owned() } else { "off".to_owned() };
        let shell = match &self.project {
            Some(_) => on(self.shell),
            None => "open in a project".to_owned(),
        };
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
            ("Shells in this project load its keys", shell),
            ("Check for a newer version", "now".to_owned()),
            ("Back up every key", "to an encrypted file…".to_owned()),
            ("Uninstall Keynook", "…".to_owned()),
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
