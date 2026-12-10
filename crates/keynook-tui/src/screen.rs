use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use keynook_core::approval::duration_text;
use keynook_core::project::{EnvName, Project};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    NewName,
    /// A value for `name`; for a new key, `share` says whether to share it once saved, which
    /// it is unless the person keeps it private. With `profile`, the value goes into
    /// that profile of the project instead of your own keys.
    Value {
        name: KeyName,
        new: bool,
        share: bool,
        environment: Option<EnvName>,
    },
    Rename(KeyName),
    /// The name of a new profile for the project.
    NewProfile,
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
    ConfirmDelete(KeyName, Option<EnvName>),
    ConfirmUninstall,
    /// The project's profiles: switch, make or delete one.
    Profiles {
        selected: usize,
    },
    /// Delete a profile and every value in it.
    ConfirmRemoveProfile(EnvName),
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
    /// How many values each of `environments` holds, in the same order, for the Profiles
    /// panel.
    pub profile_keys: Vec<usize>,
    /// Whether shells inside the project load its keys.
    pub shell: bool,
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
            profile_keys: Vec::new(),
            shell: false,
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
        self.environment = None;
        self.environments.clear();
        self.profile_keys.clear();
        self.environment_hints.clear();
        self.shell = false;
        if let Some(project) = &self.project
            && let Ok(plan) = keynook.plan(project)
        {
            self.environment = plan.environment.clone();
            self.environments = plan.entry.environments.iter().cloned().collect();
            self.profile_keys = self
                .environments
                .iter()
                .map(|profile| {
                    keynook
                        .environment_keys(project, profile)
                        .map_or(0, |keys| keys.len())
                })
                .collect();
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
            self.revealed_environment = self.read_environment_values(host);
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
            Mode::ConfirmDelete(name, Some(environment)) => {
                if self.answer(key)
                    && let Some(project) = self.project.clone()
                {
                    match host
                        .keynook()
                        .remove_from_environment(&project, &environment, &name)
                    {
                        Ok(_) => self.say(format!("Deleted {name} from {environment}")),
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
            Mode::Profiles { selected } => self.profiles_key(key, selected, host),
            Mode::ConfirmRemoveProfile(profile) => {
                let yes = self.answer(key);
                if !matches!(self.mode, Mode::Browse) {
                    return;
                }
                if yes && let Some(project) = self.project.clone() {
                    match host.keynook().remove_environment(&project, &profile) {
                        Ok(gone) => self.say(format!(
                            "Deleted {profile} and its {gone} values; your own keys stay"
                        )),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
                self.open_profiles(None);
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
                            share: true,
                            environment: None,
                        },
                        text: String::new(),
                    };
                }
                Some(_) => self.copy(host),
                None => {}
            },
            KeyCode::Char('e') => {
                if let Some(Row::Need {
                    name,
                    environment: Some(environment),
                    ..
                }) = self.selected_row().cloned()
                {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: false,
                            share: false,
                            environment: Some(environment),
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
                            environment: None,
                        },
                        text: String::new(),
                    };
                }
            }
            KeyCode::Char('p') => self.open_profiles(None),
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
                if let Some(Row::Need {
                    name,
                    environment: Some(environment),
                    ..
                }) = self.selected_row().cloned()
                {
                    self.mode = Mode::ConfirmDelete(name, Some(environment));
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

    /// Opens the Profiles panel on `chosen`, else on the profile in use.
    fn open_profiles(&mut self, chosen: Option<&EnvName>) {
        if self.project.is_none() {
            self.say("Profiles belong to a project: open Keynook inside one");
            return;
        }
        let selected = chosen
            .or(self.environment.as_ref())
            .and_then(|profile| self.environments.iter().position(|p| p == profile))
            .unwrap_or(0);
        self.mode = Mode::Profiles { selected };
    }

    fn profiles_key(&mut self, key: KeyEvent, selected: usize, host: &dyn Host) {
        let Some(project) = self.project.clone() else {
            self.mode = Mode::Browse;
            return;
        };
        let chosen = self.environments.get(selected).cloned();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'p') => self.mode = Mode::Browse,
            KeyCode::Down | KeyCode::Char('j') => {
                self.mode = Mode::Profiles {
                    selected: (selected + 1).min(self.environments.len().saturating_sub(1)),
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.mode = Mode::Profiles {
                    selected: selected.saturating_sub(1),
                }
            }
            KeyCode::Char('n') => {
                self.mode = Mode::Prompt {
                    prompt: Prompt::NewProfile,
                    text: String::new(),
                }
            }
            KeyCode::Char('d') if chosen.is_some() => {
                self.mode = Mode::ConfirmRemoveProfile(chosen.expect("checked above"));
            }
            KeyCode::Enter | KeyCode::Char(' ') if chosen.is_some() => {
                let profile = chosen.expect("checked above");
                match host.keynook().switch_environment(&project, &profile) {
                    Ok(()) => {
                        self.say(if profile.is_protected() {
                            format!(
                                "{} uses {profile} now; its keys go out only after you approve, each time",
                                project.name()
                            )
                        } else {
                            format!("{} uses {profile} now", project.name())
                        });
                        self.mode = Mode::Browse;
                        self.reload(host);
                    }
                    Err(error) => self.fail(error),
                }
            }
            _ => self.shake = SHAKE_FRAMES,
        }
    }

    /// Where tab sends a new key next: your own key shared, then private, then each
    /// profile of the project (dev, qa and prod always offered), then round again.
    pub fn next_place(
        &self,
        share: bool,
        environment: Option<&EnvName>,
    ) -> (bool, Option<EnvName>) {
        let mut choices: Vec<EnvName> = self.environments.clone();
        if self.project.is_some() {
            for name in ["dev", "qa", "prod"] {
                if let Ok(name) = EnvName::new(name)
                    && !choices.contains(&name)
                {
                    choices.push(name);
                }
            }
        }
        match environment {
            None if share => (false, None),
            None => (false, choices.first().cloned()),
            Some(current) => {
                let at = choices.iter().position(|e| e == current);
                match at.and_then(|at| choices.get(at + 1)) {
                    Some(next) => (false, Some(next.clone())),
                    None => (true, None),
                }
            }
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
        if let Some(Row::Need {
            name,
            environment: Some(environment),
            ..
        }) = self.selected_row().cloned()
        {
            let project = self.project.clone()?;
            return match host
                .keynook()
                .environment_value(&project, &environment, &name)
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
        if self.revealed.take().is_some() || self.hints.is_empty() || !self.unlock(host) {
            return;
        }
        self.revealed = Some(self.read_values(host));
        self.revealed_environment = self.read_environment_values(host);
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
        let in_environment = matches!(
            self.selected_row(),
            Some(Row::Need {
                environment: Some(_),
                ..
            })
        );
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
                if matches!(prompt, Prompt::NewProfile) {
                    self.open_profiles(None);
                } else {
                    self.mode = Mode::Browse;
                }
                return;
            }
            // A new key is shared as it's saved; tab keeps it private, or puts it in one of
            // the project's environments.
            KeyCode::Tab => {
                if let Prompt::Value {
                    new: true,
                    share,
                    environment,
                    ..
                } = &mut prompt
                {
                    let (next_share, next_environment) =
                        self.next_place(*share, environment.as_ref());
                    *share = next_share;
                    *environment = next_environment;
                }
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) if !c.is_control() => {
                let c = match prompt {
                    Prompt::Value { .. } => c,
                    Prompt::NewProfile => c.to_ascii_lowercase(),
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
            Prompt::NewProfile => {
                let Some(project) = self.project.clone() else {
                    return;
                };
                match EnvName::new(&text) {
                    Ok(profile) => {
                        match keynook.create_environment(&project, &profile) {
                            Ok(true) => self.say(format!(
                                "Made {profile}; put keys in with a, then tab to {profile}"
                            )),
                            Ok(false) => {
                                self.say(format!("{} already has {profile}", project.name()))
                            }
                            Err(error) => self.fail(error),
                        }
                        self.reload(host);
                        self.open_profiles(Some(&profile));
                    }
                    Err(error) => {
                        self.fail(error);
                        self.open_profiles(None);
                    }
                }
            }
            Prompt::NewName => match KeyName::new(text.trim()) {
                Ok(name) if self.hints.contains_key(&name) => {
                    self.say(format!("{name} is already here; press e to change it"))
                }
                Ok(name) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: true,
                            share: true,
                            environment: None,
                        },
                        text: String::new(),
                    }
                }
                Err(error) => self.fail(KeynookError::new(error.to_string())),
            },
            Prompt::Value {
                name,
                new,
                environment: Some(environment),
                ..
            } => match (SecretValue::new(text.trim()), self.project.clone()) {
                (Ok(value), Some(project)) => {
                    match keynook.add_to_environment(&project, &environment, &name, &value, !new) {
                        Ok(()) => {
                            self.say(format!("Saved {name} in {} {environment}", project.name()));
                            self.reload(host);
                        }
                        Err(error) => self.fail(error),
                    }
                }
                (Err(error), _) => self.fail(KeynookError::new(error.to_string())),
                (_, None) => self.say("Open Keynook in a project to use its profiles"),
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
