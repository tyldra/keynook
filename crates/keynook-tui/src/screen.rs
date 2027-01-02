use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use keynook_core::project::{EnvName, Project, ProjectId};
use keynook_core::release_notes::ReleaseNotes;
use keynook_core::settings::{CLIPBOARD_CHOICES, Settings};
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue, ValueHint};

/// What the view needs from the program around it.
pub trait Host {
    fn keynook(&self) -> &Keynook;
    /// The project the view was opened in.
    fn project(&self) -> Option<Project>;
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
    fn shared_changed(&self, gone: Option<&KeyName>) -> Result<(), KeynookError> {
        let _ = gone;
        Ok(())
    }
    /// Writes the agent skill, as `keynook setup` does, and says for which agents.
    fn set_up_agents(&self) -> Result<String, KeynookError> {
        Err(KeynookError::new(
            "Run keynook setup to set up coding agents.",
        ))
    }
    /// A project started or stopped loading its keys in shells: the shell block follows.
    fn shells_changed(&self) -> Result<(), KeynookError> {
        Ok(())
    }
    /// A newer version to offer in the middle of the view now, if any.
    fn offer(&self) -> Option<Offer> {
        None
    }
    /// What this version brings, the first time the view opens after an update.
    fn news(&self) -> Option<News> {
        None
    }
    /// Starts updating Keynook, which opens again after it, and says where that happens.
    fn update(&self) -> Result<Updates, KeynookError> {
        Err(KeynookError::new("Run keynook update in a terminal."))
    }
    /// How far an update in the view is.
    fn progress(&self) -> Progress {
        Progress::Done
    }
    /// Stops that update while it downloads; nothing has changed by then.
    fn stop_update(&self) {}
    /// Keeps `version` quiet for a day, or with `skip`, for good.
    fn put_off(&self, version: &str, skip: bool) -> Result<(), KeynookError> {
        let _ = (version, skip);
        Ok(())
    }
    /// Opens the page that says everything new in `version`.
    fn whats_new(&self, version: &str) -> Result<(), KeynookError> {
        Err(KeynookError::new(format!(
            "See github.com/tyldra/keynook/releases/tag/v{version}"
        )))
    }
    /// Whether new versions install by themselves.
    fn automatic_updates(&self) -> Automatic {
        Automatic::Unavailable {
            value: "not here".into(),
            reason: "Run keynook update in a terminal.".into(),
        }
    }
    /// Turns that on or off, and says what it means for this copy.
    fn set_automatic_updates(&self, on: bool) -> Result<String, KeynookError> {
        let _ = on;
        Err(KeynookError::new("Run keynook update in a terminal."))
    }
    /// Looks for a newer version now: one to offer, or what to say when there is none.
    fn check_updates(&self) -> Result<Found, KeynookError> {
        Err(KeynookError::new("Run keynook update in a terminal."))
    }
    /// Uninstalls Keynook once the view has closed, after an encrypted backup: its
    /// passphrase is typed in the terminal.
    fn uninstall(&self) -> Result<(), KeynookError> {
        Err(KeynookError::new("Run keynook uninstall in a terminal."))
    }
    /// Saves every key in a file locked with `passphrase`, and says where it went.
    fn backup(&self, passphrase: &SecretValue) -> Result<String, KeynookError> {
        let _ = passphrase;
        Err(KeynookError::new("Run keynook backup in a terminal."))
    }
}

/// A newer version, as the view offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub current: String,
    pub notes: ReleaseNotes,
    /// What to know before updating, such as who installs it.
    pub note: Option<String>,
    /// Whether Keynook can update this copy; otherwise `note` says how.
    pub can_update: bool,
}

/// What the version running now brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    pub version: String,
    /// The version it replaced.
    pub from: String,
    pub notes: ReleaseNotes,
}

/// Where an update happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Updates {
    InTheView,
    /// Its package manager may ask for a password in the terminal.
    OnceClosed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// In percent, once the size is known.
    Downloading(Option<u8>),
    Installing,
    Done,
    Failed(KeynookError),
}

/// What a check for a newer version found.
pub enum Found {
    Nothing(String),
    Newer(Offer),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Automatic {
    Switch(bool),
    /// This copy doesn't: what its row in the settings shows, and why.
    Unavailable {
        value: String,
        reason: String,
    },
}

/// The shortest passphrase a backup takes, as `keynook backup` asks.
pub const MIN_PASSPHRASE: usize = 10;

/// What the list may show of a stored value: its length and ending, or why it can't.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    Value(ValueHint),
    /// Listed, but gone by the time it was read.
    Gone,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A name the project reads whose key is missing; `key` is the key that fills it.
    Need {
        name: KeyName,
        key: KeyName,
        present: bool,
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
    /// One of its profiles: how many values it holds, how many keys the project reads that
    /// it alone lacks, and whether it is the project's default.
    Profile {
        place: Place,
        keys: usize,
        missing: usize,
        current: bool,
    },
    /// A value a profile holds, and its hint.
    ProfileKey {
        place: Place,
        name: KeyName,
        hint: Hint,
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

/// The three pages, in the order the page bar shows them: your keys with what the project
/// lacks on top, every project's profiles, and the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Keys,
    Profiles,
    Settings,
}

impl Page {
    pub const ALL: [Page; 3] = [Page::Keys, Page::Profiles, Page::Settings];

    /// The page to the right, or to the left with `back`, round again.
    fn beside(self, back: bool) -> Page {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        let count = Self::ALL.len();
        Self::ALL[if back {
            (at + count - 1) % count
        } else {
            (at + 1) % count
        }]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    /// A new key's name, and whether it will be shared or private.
    NewName {
        share: bool,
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
    /// The passphrase for a backup of every key; `first` holds it once typed, while it's
    /// typed again.
    Backup {
        first: Option<SecretValue>,
    },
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
    /// A newer version is out.
    Update(Offer),
    /// That version is on its way.
    Updating(Offer, Progress),
    /// This version is new here.
    News(News),
    /// Every key and what it does.
    Help,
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
    pub hints: HashMap<KeyName, Hint>,
    /// The keys shared with every program.
    pub shared: std::collections::BTreeSet<KeyName>,
    /// Frames left of the open panel's shake, after a key it doesn't take.
    pub shake: u8,
    pub selected: usize,
    pub search: String,
    pub mode: Mode,
    /// Every value, while tab shows them; tab again, or escape, hides them.
    pub revealed: Option<HashMap<KeyName, SecretValue>>,
    pub message: Option<(String, bool)>,
    pub settings: Settings,
    /// The selected row on the Settings page.
    pub setting: usize,
    pub quit: bool,
    /// What setting up coding agents from the welcome said, once done.
    pub agents_set_up: Option<String>,
    /// What the secret store is called here, such as "Keychain".
    pub store_name: &'static str,
    /// The project's profile in use, and all of them.
    pub environment: Option<EnvName>,
    pub environments: Vec<EnvName>,
    /// Every profile value on the Profiles page while tab shows values.
    pub revealed_profiles: HashMap<(ProjectId, EnvName, KeyName), SecretValue>,
    /// Whether shells inside the project load its keys.
    pub shell: bool,
    /// Whether new versions install by themselves.
    pub automatic: Automatic,
    pub page: Page,
}

/// Masking, the clipboard, shells in this project, automatic updates, a check for one, a backup,
/// uninstall.
pub const SETTINGS_ROWS: usize = 7;
/// The welcome's choices: add a key, set up coding agents, go to the keys.
pub const WELCOME_ROWS: usize = 3;

impl Screen {
    pub fn new(host: &dyn Host) -> Self {
        let mut screen = Self {
            project: host.project(),
            rows: Vec::new(),
            hints: HashMap::new(),
            shared: Default::default(),
            shake: 0,
            selected: 0,
            search: String::new(),
            mode: Mode::Browse,
            revealed: None,
            message: None,
            settings: host.keynook().settings(),
            setting: 0,
            quit: false,
            agents_set_up: None,
            store_name: host.keynook().store_name,
            environment: None,
            environments: Vec::new(),
            revealed_profiles: HashMap::new(),
            shell: false,
            automatic: host.automatic_updates(),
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
        if screen.mode == Mode::Browse
            && let Some(news) = host.news()
        {
            screen.mode = Mode::News(news);
        }
        screen.offer_update(host);
        if screen.message.is_none() && matches!(screen.mode, Mode::Browse | Mode::Welcome { .. }) {
            screen.message = host.announcement().map(|text| (text, false));
        }
        screen
    }

    /// Nobody pressed a key for a while: picks up changes made elsewhere, such as in another
    /// terminal, and offers a version that came out meanwhile. During an update, follows it.
    pub fn idle(&mut self, host: &dyn Host) {
        if let Mode::Updating(_, progress) = &mut self.mode {
            *progress = host.progress();
            match progress.clone() {
                Progress::Done => self.quit = true,
                Progress::Failed(error) => {
                    self.mode = Mode::Browse;
                    self.fail(error);
                }
                Progress::Downloading(_) | Progress::Installing => {}
            }
            return;
        }
        self.reload(host);
        self.offer_update(host);
    }

    /// Offers a newer version, unless a panel is open or someone is searching.
    fn offer_update(&mut self, host: &dyn Host) {
        if self.mode == Mode::Browse
            && let Some(offer) = host.offer()
        {
            self.mode = Mode::Update(offer);
        }
    }

    /// Reads the keys, the project and the hints again, keeping the selection on the same key.
    pub fn reload(&mut self, host: &dyn Host) {
        let keynook = host.keynook();
        let current = self.selected_row().cloned();
        self.settings = keynook.settings();
        self.automatic = host.automatic_updates();
        let keys = match keynook.keys() {
            Ok(keys) => keys,
            Err(error) => {
                self.message = Some((error.message, true));
                Vec::new()
            }
        };
        self.hints = hints(&keys, keynook.values_of(&keys), |key| keynook.value(key));
        self.shared = keynook.shared_keys().load();
        let filter = self.search.to_uppercase();
        let matches = |name: &KeyName| filter.is_empty() || name.as_str().contains(&filter);
        let mut rows = Vec::new();
        self.environment = None;
        self.environments.clear();
        self.shell = false;
        let mut missing = Vec::new();
        if let Some(project) = &self.project
            && let Ok(plan) = keynook.plan(project)
        {
            self.environment = plan.environment.clone();
            self.environments = plan.entry.environments.iter().cloned().collect();
            self.shell = plan.entry.shell;
            // What the project reads and lacks goes on top; the rest of what it reads is
            // among your keys, or in its profiles on the Profiles page.
            missing = plan
                .needs
                .iter()
                .filter(|n| !n.present && n.is_key())
                .filter(|n| matches(&n.need.name))
                .map(|n| Row::Need {
                    name: n.need.name.clone(),
                    key: n.need.key.clone(),
                    present: false,
                })
                .collect();
        }
        let all: Vec<Row> = keys
            .into_iter()
            .filter(|k| matches(k))
            .map(Row::Key)
            .collect();
        match self.page {
            Page::Keys => {
                let gap = !missing.is_empty();
                rows.extend(missing);
                if gap {
                    rows.push(Row::Blank);
                }
                if all.is_empty() {
                    rows.push(Row::Empty);
                }
                rows.extend(all);
            }
            Page::Profiles => rows = self.profile_rows(keynook),
            Page::Settings => {}
        }
        self.rows = rows;
        // Values on show follow an add, a change, a rename or a delete.
        if self.revealed.is_some() {
            self.revealed = Some(self.read_values(host));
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
    /// each with its profiles and the values they hold. A project's name heads its profiles
    /// only when there is more than one project.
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
        let headed = projects.len() > 1;
        let mut rows = Vec::new();
        for (project, entry) in projects {
            if headed {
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
            }
            if entry.environments.is_empty() {
                rows.push(Row::Note(
                    "No profiles yet. Press n to make one, such as dev, qa or prod.".into(),
                ));
                continue;
            }
            let current = entry.current_environment();
            let gaps = profile_gaps(keynook, &project, &entry.environments);
            for (index, profile) in entry.environments.iter().enumerate() {
                if index > 0 || headed {
                    rows.push(Row::Blank);
                }
                let place = Place {
                    project: project.clone(),
                    profile: profile.clone(),
                };
                let names = keynook.environment_keys(&project, profile);
                rows.push(Row::Profile {
                    place: place.clone(),
                    keys: names.as_ref().map_or(0, Vec::len),
                    missing: gaps.get(index).copied().unwrap_or(0),
                    current: current.as_ref() == Some(profile),
                });
                let names = match names {
                    Ok(names) => names,
                    Err(error) => {
                        rows.push(Row::Note(error.message));
                        continue;
                    }
                };
                if names.is_empty() {
                    rows.push(Row::Note("  empty: press a to add its first value".into()));
                }
                let read = keynook.environment_values(&project, profile, &names);
                let hints: Vec<(KeyName, Hint)> = hints(&names, read, |name| {
                    keynook.environment_value(&project, profile, name)
                });
                for (name, hint) in hints {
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

    /// Shows `page`. The Profiles page opens on the project's default profile.
    fn go(&mut self, page: Page, host: &dyn Host) {
        self.page = page;
        self.search.clear();
        self.selected = 0;
        self.setting = 0;
        self.reload(host);
        if page != Page::Profiles {
            return;
        }
        let here = self.project.as_ref();
        if let Some(index) = self.rows.iter().position(|row| {
            matches!(row, Row::Profile { place, current: true, .. } if Some(&place.project) == here)
        }) {
            self.selected = index;
        }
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
            match &self.mode {
                Mode::Browse => self.quit = true,
                Mode::Updating(offer, progress) => {
                    self.updating_key(KeyCode::Esc, &offer.clone(), &progress.clone(), host);
                }
                _ => self.mode = Mode::Browse,
            }
            return;
        }
        // No other ctrl key does anything here. AltGr, which types characters, is ctrl and alt.
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
            && matches!(key.code, KeyCode::Char(_))
        {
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
                            if was_shared && let Err(error) = host.shared_changed(Some(&name)) {
                                self.fail(error);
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
            Mode::Update(offer) => self.update_key(key, &offer, host),
            Mode::Updating(offer, progress) => {
                self.updating_key(key.code, &offer, &progress, host);
            }
            Mode::News(news) => match key.code {
                KeyCode::Enter | KeyCode::Esc => {
                    self.mode = Mode::Browse;
                    self.offer_update(host);
                }
                KeyCode::Char('n' | 'N') => {
                    if let Err(error) = host.whats_new(&news.version) {
                        self.fail(error);
                    }
                }
                _ => self.shake = SHAKE_FRAMES,
            },
            Mode::Help => match key.code {
                KeyCode::Char('q') => self.quit = true,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Enter => self.mode = Mode::Browse,
                _ => {}
            },
            Mode::ConfirmRemoveProfile(place, _) => {
                if self.answer(key) {
                    match host
                        .keynook()
                        .remove_environment(&place.project, &place.profile)
                    {
                        Ok(gone) => self.say(format!(
                            "Deleted {} and its {gone} value{}; your own keys stay",
                            place.profile,
                            if gone == 1 { "" } else { "s" }
                        )),
                        Err(error) => self.fail(error),
                    }
                    self.reload(host);
                }
            }
            Mode::Welcome { selected } => self.welcome_key(key, selected, host),
        }
    }

    /// Text pasted at once. It goes where typing goes, and only there: on the list each
    /// character would be a command.
    pub fn paste(&mut self, pasted: &str, host: &dyn Host) {
        let pasted = pasted.trim();
        match &mut self.mode {
            Mode::Search => {
                self.search
                    .extend(pasted.chars().filter(|&c| is_searchable(c)));
                self.reload(host);
            }
            Mode::Prompt { prompt, text } => {
                self.message = None;
                if pasted.contains(['\n', '\r']) {
                    self.shake = SHAKE_FRAMES;
                    self.fail(KeynookError::new(
                        "That's more than one line, so nothing was pasted",
                    ));
                    return;
                }
                text.extend(pasted.chars().filter_map(|c| prompt.typed(c)));
            }
            _ => {}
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

    fn update_key(&mut self, key: KeyEvent, offer: &Offer, host: &dyn Host) {
        let done = match key.code {
            KeyCode::Char('u' | 'U') if offer.can_update => match host.update() {
                Ok(Updates::InTheView) => {
                    self.mode = Mode::Updating(offer.clone(), Progress::Downloading(None));
                    return;
                }
                Ok(Updates::OnceClosed) => {
                    self.quit = true;
                    Ok(())
                }
                Err(error) => Err(error),
            },
            KeyCode::Char('l' | 'L') | KeyCode::Esc => host.put_off(&offer.version, false),
            KeyCode::Char('s' | 'S') => host.put_off(&offer.version, true).map(|()| {
                self.say(format!(
                    "Skipping {}; the next version is offered",
                    offer.version
                ));
            }),
            KeyCode::Char('n' | 'N') => {
                // The panel stays: this is for deciding.
                if let Err(error) = host.whats_new(&offer.version) {
                    self.fail(error);
                }
                return;
            }
            _ => {
                self.shake = SHAKE_FRAMES;
                return;
            }
        };
        self.mode = Mode::Browse;
        if let Err(error) = done {
            self.fail(error);
        }
    }

    /// Only a download can be stopped: the version is on offer again.
    fn updating_key(&mut self, code: KeyCode, offer: &Offer, progress: &Progress, host: &dyn Host) {
        if code == KeyCode::Esc && matches!(progress, Progress::Downloading(_)) {
            host.stop_update();
            self.mode = Mode::Update(offer.clone());
        } else {
            self.shake = SHAKE_FRAMES;
        }
    }

    fn toggle_automatic(&mut self, host: &dyn Host) {
        match self.automatic.clone() {
            Automatic::Switch(on) => match host.set_automatic_updates(!on) {
                Ok(text) => {
                    self.automatic = host.automatic_updates();
                    self.say(text);
                }
                Err(error) => self.fail(error),
            },
            Automatic::Unavailable { reason, .. } => self.say(reason),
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
                        prompt: Prompt::NewName { share: true },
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
        // Keys every page takes.
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Left | KeyCode::Right => {
                let page = self.page.beside(key.code == KeyCode::Left);
                self.go(page, host);
            }
            KeyCode::Char('p') => {
                let page = if self.page == Page::Profiles {
                    Page::Keys
                } else {
                    Page::Profiles
                };
                self.go(page, host);
            }
            KeyCode::Char('s') => {
                let page = if self.page == Page::Settings {
                    Page::Keys
                } else {
                    Page::Settings
                };
                self.go(page, host);
            }
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Esc => {
                if !self.search.is_empty() {
                    self.search.clear();
                    self.reload(host);
                } else if self.revealed.take().is_none() && self.page != Page::Keys {
                    self.go(Page::Keys, host);
                }
            }
            _ if self.page == Page::Settings => self.settings_key(key, host),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(10),
            KeyCode::PageUp => self.step(-10),
            KeyCode::Home | KeyCode::Char('g') => self.step(-10_000),
            KeyCode::End | KeyCode::Char('G') => self.step(10_000),
            KeyCode::Char('/') => self.mode = Mode::Search,
            KeyCode::Tab => self.reveal(host),
            KeyCode::Char('c') => self.copy(host),
            KeyCode::Char('[') => self.shift_default(true, host),
            KeyCode::Char(']') => self.shift_default(false, host),
            _ if self.page == Page::Profiles => self.profiles_page(key, host),
            _ => self.keys_page(key, host),
        }
    }

    /// Keys on your keys: each acts on the selected key.
    fn keys_page(&mut self, key: KeyEvent, host: &dyn Host) {
        match key.code {
            KeyCode::Char('a') => {
                self.mode = Mode::Prompt {
                    prompt: Prompt::NewName { share: true },
                    text: String::new(),
                }
            }
            KeyCode::Enter => match self.selected_row().cloned() {
                Some(Row::Need { key, .. }) => {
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
                if let Some(name) = self.selected_key().cloned() {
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
            KeyCode::Char('r') => {
                if let Some(name) = self
                    .selected_key()
                    .cloned()
                    .filter(|n| self.hints.contains_key(n))
                {
                    self.mode = Mode::Prompt {
                        text: String::new(),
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
                    self.mode = Mode::ConfirmDelete(name, None);
                }
            }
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
            _ => {}
        }
    }

    /// Makes the profile before or after the default the project's default.
    fn shift_default(&mut self, back: bool, host: &dyn Host) {
        let Some(project) = self.project.clone() else {
            return self.say("Open Keynook in a project to pick its default profile");
        };
        let count = self.environments.len();
        if count == 0 {
            return self.say("Make a profile first: p, then n");
        }
        let at = self
            .environment
            .as_ref()
            .and_then(|e| self.environments.iter().position(|x| x == e));
        let next = match (at, back) {
            (Some(i), false) => (i + 1) % count,
            (Some(i), true) => (i + count - 1) % count,
            (None, _) => 0,
        };
        let place = Place {
            project,
            profile: self.environments[next].clone(),
        };
        self.use_profile(&place, host);
    }

    /// The selected value when it comes from a profile, and where it lives.
    fn selected_profile_value(&self) -> Option<(KeyName, Place)> {
        match self.selected_row()? {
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
            KeyCode::Char('n') => match place.map(|p| p.project).or_else(|| self.project.clone()) {
                Some(project) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::NewProfile(project),
                        text: String::new(),
                    }
                }
                None => self.say("Open Keynook in a project to make its first profile"),
            },
            KeyCode::Char('a') => match place.or_else(|| self.default_place()) {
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
                    "{} is {}'s default already",
                    place.profile,
                    place.project.name()
                )),
                Some(Row::ProfileKey { .. }) => self.copy(host),
                _ => {}
            },
            KeyCode::Char('r') => match row {
                Some(Row::ProfileKey { place, name, .. }) => {
                    self.mode = Mode::Prompt {
                        text: String::new(),
                        prompt: Prompt::RenameProfileKey(place, name),
                    }
                }
                Some(Row::Profile { place, .. }) => {
                    self.mode = Mode::Prompt {
                        text: String::new(),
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

    /// The default profile of the project here, where a new profile value goes when no
    /// profile is selected.
    fn default_place(&self) -> Option<Place> {
        Some(Place {
            project: self.project.clone()?,
            profile: self.environment.clone()?,
        })
    }

    /// Makes `place` its project's default profile: what plain `keynook run` and its shells
    /// get. Every profile stays usable by name.
    fn use_profile(&mut self, place: &Place, host: &dyn Host) {
        let (project, profile) = (place.project.name(), &place.profile);
        match host
            .keynook()
            .switch_environment(&place.project, &place.profile)
        {
            Ok(()) => {
                self.say(format!(
                    "{profile} is {project}'s default now: plain keynook run and its shells get it"
                ));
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
        if self.revealed.take().is_some() || nothing {
            return;
        }
        self.revealed = Some(self.read_values(host));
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
        if !in_environment
            && self
                .selected_key()
                .is_none_or(|n| !self.hints.contains_key(n))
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
            KeyCode::Char(c) if is_searchable(c) => self.search.push(c),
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
            // A new key is shared as it's saved; tab keeps it private. Profile values are
            // added on the Profiles page.
            KeyCode::Tab | KeyCode::BackTab => {
                if let Prompt::NewName { share }
                | Prompt::Value {
                    new: true,
                    share,
                    place: None,
                    ..
                } = &mut prompt
                {
                    *share = !*share;
                }
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => text.extend(prompt.typed(c)),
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
        let renaming = matches!(
            prompt,
            Prompt::Rename(_) | Prompt::RenameProfile(_) | Prompt::RenameProfileKey(..)
        );
        if renaming && text.trim().is_empty() {
            // Nothing typed yet: the rename stays open.
            self.mode = Mode::Prompt { prompt, text };
            self.shake = SHAKE_FRAMES;
            return;
        }
        match prompt {
            Prompt::Backup { first: None } => {
                let passphrase = SecretValue::new(text.clone()).ok();
                match passphrase.filter(|_| text.chars().count() >= MIN_PASSPHRASE) {
                    Some(first) => {
                        self.mode = Mode::Prompt {
                            prompt: Prompt::Backup { first: Some(first) },
                            text: String::new(),
                        }
                    }
                    None => {
                        self.mode = Mode::Prompt { prompt, text };
                        self.shake = SHAKE_FRAMES;
                        self.fail(KeynookError::new(format!(
                            "{MIN_PASSPHRASE} characters or more"
                        )));
                    }
                }
            }
            Prompt::Backup { first: Some(first) } => {
                if text != first.exposed() {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Backup { first: None },
                        text: String::new(),
                    };
                    self.shake = SHAKE_FRAMES;
                    return self.fail(KeynookError::new(
                        "They don't match; type the passphrase again",
                    ));
                }
                match host.backup(&first) {
                    Ok(done) => self.say(done),
                    Err(error) => self.fail(error),
                }
            }
            Prompt::NewProfile(project) => match EnvName::new(&text) {
                Ok(profile) => {
                    match keynook.create_environment(&project, &profile) {
                        Ok(true) => self.say(format!("Made {profile}; press a to put keys in it")),
                        Ok(false) => self.say(format!("{} already has {profile}", project.name())),
                        Err(error) => return self.fail(error),
                    }
                    if self.page == Page::Profiles {
                        self.reload(host);
                    } else {
                        self.go(Page::Profiles, host);
                    }
                    self.select_row(&Row::Profile {
                        place: Place { project, profile },
                        keys: 0,
                        missing: 0,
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
            Prompt::NewName { share } => match KeyName::new(text.trim()) {
                Ok(name) if self.hints.contains_key(&name) => {
                    self.say(format!("{name} is already here; press e to change it"))
                }
                Ok(name) => {
                    self.mode = Mode::Prompt {
                        prompt: Prompt::Value {
                            name,
                            new: true,
                            share,
                            place: None,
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
                                hint: Hint::Gone,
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
                            missing: 0,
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
                                hint: Hint::Gone,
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
                        if !new
                            && self.shared.contains(&name)
                            && let Err(error) = host.shared_changed(None)
                        {
                            self.fail(error);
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
                        self.say(format!("Renamed {old} to {new}"));
                        if self.shared.contains(&old)
                            && let Err(error) = host.shared_changed(Some(&old))
                        {
                            self.fail(error);
                        }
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

    /// Keys on the Settings page: up and down pick a setting, enter changes it or runs it.
    fn settings_key(&mut self, key: KeyEvent, host: &dyn Host) {
        let selected = self.setting;
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.setting = (selected + 1).min(SETTINGS_ROWS - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => self.setting = selected.saturating_sub(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let mut settings = self.settings.clone();
                match selected {
                    0 => settings.mask = !settings.mask,
                    1 => {
                        settings.clipboard_seconds =
                            cycle(&CLIPBOARD_CHOICES, settings.clipboard_seconds, false)
                    }
                    2 => return self.toggle_shell(host),
                    3 => return self.toggle_automatic(host),
                    4 => {
                        match host.check_updates() {
                            Ok(Found::Nothing(text)) => self.say(text),
                            Ok(Found::Newer(offer)) => self.mode = Mode::Update(offer),
                            Err(error) => self.fail(error),
                        }
                        return;
                    }
                    5 => {
                        self.mode = Mode::Prompt {
                            prompt: Prompt::Backup { first: None },
                            text: String::new(),
                        };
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

    /// Turns loading the project's keys in its shells on or off.
    fn toggle_shell(&mut self, host: &dyn Host) {
        let Some(project) = self.project.clone() else {
            self.say("Open Keynook in a project to load its keys in its shells");
            return;
        };
        let on = !self.shell;
        match host.keynook().set_shell(&project, on) {
            Ok(()) => {
                self.shell = on;
                self.say(if on {
                    format!("New shells in {} load its keys", project.name())
                } else {
                    format!("Shells in {} no longer load its keys", project.name())
                });
                if let Err(error) = host.shells_changed() {
                    self.fail(error);
                }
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
        let automatic = match &self.automatic {
            Automatic::Switch(is_on) => on(*is_on),
            Automatic::Unavailable { value, .. } => value.clone(),
        };
        [
            ("Hide values in command output", on(self.settings.mask)),
            (
                "Clear the clipboard after",
                format!("{} seconds", self.settings.clipboard_seconds),
            ),
            ("Shells in this project load its keys", shell),
            ("Update automatically", automatic),
            (
                "Check for a newer version",
                format!("you have {}", env!("CARGO_PKG_VERSION")),
            ),
            ("Back up every key", "enter".to_owned()),
            ("Uninstall Keynook", "enter".to_owned()),
        ]
    }
}

impl Prompt {
    /// `c` as this prompt takes it: names in capitals, profiles in small letters.
    fn typed(&self, c: char) -> Option<char> {
        (!c.is_control()).then(|| match self {
            Self::Value { .. } | Self::Backup { .. } => c,
            Self::NewProfile(_) | Self::RenameProfile(_) => c.to_ascii_lowercase(),
            _ => c.to_ascii_uppercase(),
        })
    }
}

/// Key names hold nothing else.
fn is_searchable(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn cycle(choices: &[u32], current: u32, back: bool) -> u32 {
    let position = choices.iter().position(|&c| c == current);
    match (position, back) {
        (Some(i), false) => choices[(i + 1) % choices.len()],
        (Some(i), true) => choices[(i + choices.len() - 1) % choices.len()],
        (None, _) => choices[0],
    }
}

/// Each key's hint, from values read all at once. When that fails, each is read on its own,
/// so one unreadable value shows as such without hiding the rest.
fn hints<T>(
    keys: &[KeyName],
    read: Result<Vec<(KeyName, Option<SecretValue>)>, KeynookError>,
    one: impl Fn(&KeyName) -> Result<Option<SecretValue>, KeynookError>,
) -> T
where
    T: FromIterator<(KeyName, Hint)>,
{
    let hint = |value: Result<Option<SecretValue>, KeynookError>| match value {
        Ok(Some(value)) => Hint::Value(ValueHint::of(&value)),
        Ok(None) => Hint::Gone,
        Err(_) => Hint::Unreadable,
    };
    match read {
        Ok(read) => read
            .into_iter()
            .map(|(key, value)| (key, hint(Ok(value))))
            .collect(),
        Err(_) => keys
            .iter()
            .map(|key| (key.clone(), hint(one(key))))
            .collect(),
    }
}

/// How many keys the project reads that each profile lacks, leaving out those every
/// profile lacks: those are missing from your own keys, and show on the main page.
fn profile_gaps(
    keynook: &Keynook,
    project: &Project,
    profiles: &std::collections::BTreeSet<EnvName>,
) -> Vec<usize> {
    let lacks: Vec<std::collections::BTreeSet<KeyName>> = profiles
        .iter()
        .map(|profile| {
            keynook
                .env_file_plan(project, Some(profile))
                .map(|plan| {
                    plan.needs
                        .iter()
                        .filter(|n| !n.present && n.is_key())
                        .map(|n| n.need.name.clone())
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    let everywhere: std::collections::BTreeSet<KeyName> = lacks
        .iter()
        .skip(1)
        .fold(lacks.first().cloned().unwrap_or_default(), |all, one| {
            all.intersection(one).cloned().collect()
        });
    lacks
        .iter()
        .map(|one| one.difference(&everywhere).count())
        .collect()
}
