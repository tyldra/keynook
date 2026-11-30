use std::collections::BTreeSet;

use keynook_core::doctor::DoctorCheck;
use keynook_core::import::ImportReport;
use keynook_core::key_file::KeyFileFormat;
use keynook_core::preferences::Accent;
use keynook_core::profile_book::ProfileBook;
use keynook_core::project::Profile;
use keynook_core::vault::{LookupResult, Outcome};
use keynook_core::{KeyName, KeyScope, KeynookError, Publication, SecretValue, Vault};

use crate::key::{Key, MouseAction};
use crate::list_items::{ListItem, ProfileReach, ProfileView, list_items};
use crate::panel::{Click, Frame};
use crate::profiles_page::{ProfileEdit, PutForm, edit_with_vault};
use crate::rows::{KeyRow, Place, scope_label};
use crate::settings::{
    FoundKeys, SettingsAccess, SettingsChange, SettingsRow, SettingsState, SetupPart, StarterPart,
    UiExit, UninstallPart,
};
use crate::text_input::TextInput;

type Fallible<T> = Result<T, KeynookError>;
type CopyFn = Box<dyn Fn(&KeyName, &SecretValue) -> Fallible<()>>;
type ReadFn = Box<dyn Fn(&str) -> Fallible<String>>;
type ExportFn = Box<dyn Fn(&str) -> Fallible<usize>>;
type EditProfilesFn = Box<dyn Fn(ProfileEdit) -> Fallible<String>>;
type SwitchFn = Box<dyn Fn(Option<Profile>, ProfileReach) -> Fallible<String>>;
type SuggestFn = Box<dyn Fn(&str) -> Vec<String>>;

/// What the screen needs from the rest of Keynook. The command-line program supplies the
/// clipboard, the checks and file reading; tests supply stand-ins.
pub struct ScreenServices {
    pub vault: Vault,
    pub copy: CopyFn,
    pub checks: Box<dyn Fn() -> Vec<DoctorCheck>>,
    pub read_file: ReadFn,
    /// Settings, when this screen can change them.
    pub settings: Option<SettingsAccess>,
    /// Writes every key to the file at a path, in the format its extension names; returns how
    /// many it wrote.
    pub export: Option<ExportFn>,
    /// Shell startup files that set keys in plain text, for the list to offer to import.
    pub plain_text_keys: Box<dyn Fn() -> Vec<FoundKeys>>,
    /// Seconds since some fixed moment, for notices and double clicks.
    pub now: Box<dyn Fn() -> f64>,
    /// The profile on where the screen opened, and the project there.
    pub profile: Box<dyn Fn() -> ProfileView>,
    /// Switches the profile for the project's folder or everywhere; returns what to tell the
    /// person. None where switching isn't available.
    pub switch_profile: Option<SwitchFn>,
    /// Files near the typed path that import could read, for the import dialog to suggest.
    pub import_suggestions: SuggestFn,
    /// Makes a change to the profiles and says what it did.
    pub edit_profiles: EditProfilesFn,
    /// What the secret store is called here, for messages.
    pub store_name: String,
}

impl ScreenServices {
    pub fn new(
        vault: Vault,
        copy: impl Fn(&KeyName, &SecretValue) -> Fallible<()> + 'static,
        checks: impl Fn() -> Vec<DoctorCheck> + 'static,
        read_file: impl Fn(&str) -> Fallible<String> + 'static,
    ) -> Self {
        let start = std::time::Instant::now();
        let profile_vault = vault.clone();
        Self {
            vault,
            copy: Box::new(copy),
            checks: Box::new(checks),
            read_file: Box::new(read_file),
            settings: None,
            export: None,
            plain_text_keys: Box::new(Vec::new),
            now: Box::new(move || start.elapsed().as_secs_f64()),
            profile: Box::new(ProfileView::default),
            switch_profile: None,
            import_suggestions: Box::new(|_| Vec::new()),
            edit_profiles: Box::new(move |edit| edit_with_vault(&profile_vault, edit)),
            store_name: "secret store".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Field {
    pub input: TextInput,
    pub error: Option<String>,
}

impl Field {
    pub fn with(text: &str) -> Self {
        Self {
            input: TextInput::new(text),
            error: None,
        }
    }
}

/// The parts of the add dialog, in focus order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AddPart {
    Name,
    Value,
    Scope,
    Profile,
    Cancel,
    Add,
}

impl AddPart {
    pub fn from_index(index: usize) -> Option<Self> {
        [
            Self::Name,
            Self::Value,
            Self::Scope,
            Self::Profile,
            Self::Cancel,
            Self::Add,
        ]
        .get(index)
        .copied()
    }
}

/// The add dialog: a name, a value, where the key goes, its profile and two buttons, one part
/// focused at a time. Enter on a field or the options moves on; only a button acts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddForm {
    pub name: Field,
    pub value: Field,
    pub scope: usize,
    /// 0 for the name itself, else one more than the profile's place in the choices.
    pub profile: usize,
    pub focus: AddPart,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            name: Field::default(),
            value: Field::default(),
            scope: 0,
            profile: 0,
            focus: AddPart::Name,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilePart {
    Pick,
    Reach,
    Cancel,
    Apply,
}

impl ProfilePart {
    pub const ALL: [ProfilePart; 4] = [Self::Pick, Self::Reach, Self::Cancel, Self::Apply];
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// The profile dialog: a profile, or none, and where the switch applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileForm {
    /// 0 for none, else one more than the profile's place in the choices.
    pub pick: usize,
    pub reach: usize,
    pub focus: ProfilePart,
    /// Opened from the Profiles page, which it goes back to.
    pub from_page: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Search,
    Add(AddForm),
    Rename(KeyName, Field),
    NewValue(KeyName, Field),
    Scope(KeyName, usize),
    Delete(KeyName, bool),
    ImportFile(Field),
    Checks(Vec<DoctorCheck>),
    /// Settings, drawn in place of the panels rather than as a dialog.
    Settings(SettingsState, SettingsRow),
    /// Connect terminals and apps, offered the first time the screen opens.
    Setup {
        terminals: bool,
        apps: bool,
        focus: SetupPart,
    },
    Uninstall(UninstallPart),
    /// The export dialog; from_uninstall says where escape goes back to.
    ExportFile(Field, bool),
    /// A newer version is out: Later or Update now.
    Update {
        version: String,
        install_focused: bool,
        from_settings: bool,
    },
    /// Everything that can be done with one key, from space or a right click.
    Actions(KeyName, usize),
    /// Every action and every key, found by typing part of its name: ctrl k.
    Palette(Field, usize),
    /// Which profile fills the names, and how far the switch reaches.
    Profile(ProfileForm),
    /// The Profiles page, in the panels' place, with its cursor: p.
    Profiles(usize),
    /// A name for a new profile, or a new name for one.
    ProfileName(Option<Profile>, Field),
    /// Deleting a profile; true when Delete is focused.
    DeleteProfile(Profile, bool),
    /// Putting one of the keys in no profile into one.
    PutKey(PutForm),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Done,
    Problem,
    Info,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    pub tone: Tone,
    /// A problem or a piece of information stays until the next key or click; news fades.
    pub until: f64,
}

/// What can be done with one key, in the order the actions menu lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Copy,
    Values,
    NewValue,
    Scope,
    Profile,
    Rename,
    Delete,
}

impl KeyAction {
    pub const ALL: [KeyAction; 7] = [
        Self::Copy,
        Self::Values,
        Self::NewValue,
        Self::Scope,
        Self::Profile,
        Self::Rename,
        Self::Delete,
    ];

    /// The key that does the same in the list.
    pub fn shortcut(self) -> Key {
        match self {
            Self::Copy => Key::Enter,
            Self::Values => Key::Tab,
            Self::NewValue => Key::Character('e'),
            Self::Scope => Key::Character('s'),
            Self::Profile => Key::Character('p'),
            Self::Rename => Key::Character('r'),
            Self::Delete => Key::Character('d'),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "⏎",
            Self::Values => "tab",
            Self::NewValue => "e",
            Self::Scope => "s",
            Self::Profile => "p",
            Self::Rename => "r",
            Self::Delete => "d",
        }
    }

    pub fn title(self, values_shown: bool) -> &'static str {
        match self {
            Self::Copy => "Copy the value",
            Self::Values if values_shown => "Hide values",
            Self::Values => "Show every value",
            Self::NewValue => "Give it a new value",
            Self::Scope => "Choose where it goes",
            Self::Profile => "Profiles",
            Self::Rename => "Rename it",
            Self::Delete => "Delete it",
        }
    }
}

/// A command the palette finds: an action, or copying a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteRun {
    Key(Key),
    Copy(KeyName),
    /// Publishing has no key of its own.
    Publish,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteCommand {
    pub title: String,
    pub label: String,
    pub run: PaletteRun,
}

/// The full-screen key manager: its state, what each key and click does, and what it draws.
/// It draws values only while tab has them shown, holds them only that long, and always opens
/// with them hidden.
///
/// A header line names the profile on and the project. The keys sit in one panel with the
/// search box above them, and a line under them says what the selected one does; the
/// hints for the keys that work now run along the bottom. Settings take the panels' place.
/// Anything that asks for input or confirmation opens as a dialog in the middle of the screen,
/// over the dimmed screen, and closes with escape.
pub struct KeynookScreen {
    pub services: ScreenServices,
    /// Whether the terminal reported its colours, so the selection can be a soft surface with a
    /// marker instead of a reverse bar.
    pub draws_surfaces: bool,
    pub rows: Vec<KeyRow>,
    pub load_error: Option<String>,
    pub filter: TextInput,
    pub cursor: usize,
    pub scroll: usize,
    pub page_size: usize,
    pub mode: Mode,
    pub notice: Option<Notice>,
    pub last_click: Option<(usize, f64)>,
    /// The values tab shows, read when it's pressed and dropped when it's pressed again; none
    /// while they're hidden. Never saved, so the screen always opens with them hidden.
    pub shown_values: Option<std::collections::HashMap<KeyName, SecretValue>>,
    /// Where the mouse pointer is, from the last movement the terminal reported.
    pub pointer: Option<(usize, usize)>,
    /// The accent chosen in Settings, which the palette follows.
    pub accent: Accent,
    /// The profile on and the project here, read with the keys.
    pub profile_view: ProfileView,
    /// The person's profiles and the keys in each, read again with the keys.
    pub book: ProfileBook,
    /// This version, and a newer one when the last check found it, for the header.
    pub version: Option<String>,
    pub newer_version: Option<String>,
    /// Names whose profile keys are folded away under them.
    pub folded: BTreeSet<KeyName>,
    /// Startup files with keys in plain text, offered while there are no keys.
    pub found: Vec<FoundKeys>,
    /// Why the screen closed, once it has.
    pub exit: UiExit,
}

impl KeynookScreen {
    pub fn new(services: ScreenServices) -> Self {
        Self {
            services,
            draws_surfaces: false,
            rows: Vec::new(),
            load_error: None,
            filter: TextInput::default(),
            cursor: 0,
            scroll: 0,
            page_size: 10,
            mode: Mode::Browse,
            notice: None,
            last_click: None,
            shown_values: None,
            pointer: None,
            accent: Accent::Terminal,
            profile_view: ProfileView::default(),
            book: ProfileBook::default(),
            version: None,
            newer_version: None,
            folded: BTreeSet::new(),
            found: Vec::new(),
            exit: UiExit::Quit,
        }
    }

    /// Opens the setup dialog, both parts ticked, as the first thing on screen.
    pub fn offer_setup(&mut self) {
        self.mode = Mode::Setup {
            terminals: true,
            apps: true,
            focus: SetupPart::SetUp,
        };
    }

    /// Opens the update dialog for a newer version, once per version, as the first thing on
    /// screen.
    pub fn offer_update(&mut self, version: &str) {
        if let Some(settings) = &self.services.settings {
            let _ = (settings.apply)(SettingsChange::UpdateOffered(version.into()));
        }
        self.mode = Mode::Update {
            version: version.into(),
            install_focused: true,
            from_settings: false,
        };
    }

    /// Shows a line, such as a newer version being out, until the next key or click.
    pub fn announce(&mut self, text: &str) {
        self.notice = Some(Notice {
            text: text.into(),
            tone: Tone::Info,
            until: f64::INFINITY,
        });
    }

    // MARK: - State

    /// The profiles to offer: the project's, when it names some, else the person's own.
    pub fn profile_choices(&self) -> Vec<Profile> {
        if self.profile_view.profiles.is_empty() {
            self.book.profiles.clone()
        } else {
            self.profile_view.profiles.clone()
        }
    }

    /// The lines of the list: every key matching the search, profile keys under their names.
    pub fn visible_items(&self) -> Vec<ListItem> {
        list_items(&self.rows, &self.book, &self.folded, &self.filter.text())
    }

    pub fn selected_item(&self) -> Option<ListItem> {
        self.visible_items().into_iter().nth(self.cursor)
    }

    /// The selected key; none on a name with only profile keys.
    pub fn selected(&self) -> Option<KeyRow> {
        self.selected_item().and_then(|item| item.row().cloned())
    }

    /// Where a key, or a name over profile keys, is in the list.
    pub fn index_of(&self, name: &KeyName) -> Option<usize> {
        self.visible_items()
            .iter()
            .position(|item| item.name() == name)
    }

    /// The ways to bring keys in, offered in the list while there are none.
    pub fn starter_parts(&self) -> Vec<StarterPart> {
        self.found
            .iter()
            .cloned()
            .map(StarterPart::ImportFound)
            .chain([StarterPart::AddKey, StarterPart::ImportFile])
            .collect()
    }

    /// The profile that fills `base` now, when one of its profile keys does.
    pub fn profile_in_use(&self, base: &KeyName) -> Option<Profile> {
        let profile = self.profile_view.profile.clone()?;
        let key = self.book.key_for(base, &profile)?;
        self.rows
            .iter()
            .any(|row| &row.name == key)
            .then_some(profile)
    }

    pub fn is_dialog_open(&self) -> bool {
        !matches!(
            self.mode,
            Mode::Browse | Mode::Search | Mode::Settings(..) | Mode::Profiles(_)
        )
    }

    pub fn gives_apps(&self) -> bool {
        self.services.vault.gives_apps_keys()
    }

    /// Reads every key again, keeping the selection on the same name when it still exists.
    pub fn reload(&mut self, selecting: Option<KeyName>) {
        let keep = selecting.or_else(|| self.selected_item().map(|item| item.name().clone()));
        self.profile_view = (self.services.profile)();
        self.book = self.services.vault.profile_book().unwrap_or_default();
        if let Some(settings) = &self.services.settings {
            let state = (settings.load)();
            self.version = Some(state.version);
            self.newer_version = state.newer_version;
        }
        match self.services.vault.status() {
            Ok(statuses) => {
                self.rows = statuses.iter().map(KeyRow::new).collect();
                self.load_error = None;
                if self.shown_values.is_some() {
                    self.read_values();
                }
            }
            Err(error) => {
                self.rows.clear();
                self.load_error = Some(error.message);
            }
        }
        self.found = if self.rows.is_empty() && self.load_error.is_none() {
            (self.services.plain_text_keys)()
        } else {
            Vec::new()
        };
        if let Some(keep) = keep
            && let Some(index) = self.index_of(&keep)
        {
            self.cursor = index;
        }
        self.clamp_cursor();
    }

    /// Scrolls so the selection is on screen in a window `height` lines tall.
    pub fn prepare(&mut self, height: usize) {
        self.page_size = Self::list_height(height, true);
        self.clamp_cursor();
        if self.cursor < self.scroll {
            self.scroll = self.cursor;
        }
        if self.cursor >= self.scroll + self.page_size {
            self.scroll = self.cursor + 1 - self.page_size;
        }
        self.scroll = self
            .scroll
            .min(self.visible_items().len().saturating_sub(self.page_size));
    }

    pub fn clamp_cursor(&mut self) {
        let count = if self.rows.is_empty() && self.load_error.is_none() {
            self.starter_parts().len()
        } else {
            self.visible_items().len()
        };
        self.cursor = self.cursor.min(count.saturating_sub(1));
    }

    fn move_cursor(&mut self, delta: isize) {
        self.cursor = self.cursor.saturating_add_signed(delta);
    }

    pub(crate) fn say(&mut self, text: impl Into<String>, tone: Tone) {
        let until = if tone == Tone::Done {
            (self.services.now)() + 5.0
        } else {
            f64::INFINITY
        };
        self.notice = Some(Notice {
            text: text.into(),
            tone,
            until,
        });
    }

    pub(crate) fn fail(&mut self, error: KeynookError) {
        let text = match error.hint {
            Some(hint) => format!("{} {hint}", error.message),
            None => error.message,
        };
        self.say(text, Tone::Problem);
    }

    // MARK: - Keys and clicks

    /// Handles a key, a paste or a mouse event, reading clicks against the frame on screen.
    /// Returns false when the person quits.
    pub fn respond(&mut self, key: Key, frame: &Frame) -> bool {
        let Key::Mouse(mouse) = key else {
            return self.handle(key);
        };
        match mouse.action {
            MouseAction::Move => {
                self.pointer = Some((mouse.row, mouse.column));
                true
            }
            MouseAction::Press if mouse.button == 0 => {
                self.pointer = Some((mouse.row, mouse.column));
                self.click(frame.click(mouse.row, mouse.column))
            }
            MouseAction::Press if mouse.button == 2 => {
                // A right click on a key opens its actions, as a context menu would.
                if let Click::Row(index) = frame.click(mouse.row, mouse.column)
                    && !self.is_dialog_open()
                    && !self.rows.is_empty()
                {
                    self.mode = Mode::Browse;
                    self.cursor = index;
                    self.clamp_cursor();
                    self.open_actions();
                }
                true
            }
            MouseAction::WheelUp | MouseAction::WheelDown => {
                let key = if mouse.action == MouseAction::WheelUp {
                    Key::Up
                } else {
                    Key::Down
                };
                if !self.is_dialog_open() || self.scrolls_with_wheel() {
                    self.handle(key)
                } else {
                    true
                }
            }
            _ => true,
        }
    }

    /// Handles one key. Returns false when the person quits.
    pub fn handle(&mut self, key: Key) -> bool {
        if self.notice.as_ref().is_some_and(|n| n.tone != Tone::Done) {
            self.notice = None;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match mode {
            Mode::Browse => return self.browse(key),
            Mode::Search => {
                self.mode = Mode::Search;
                self.search(key);
            }
            Mode::Add(mut form) => {
                self.mode = Mode::Add(form.clone());
                self.add(&mut form, key);
            }
            Mode::Rename(name, mut field) => {
                if self.edit(&mut field, &key, true, false) {
                    self.mode = Mode::Rename(name, field);
                } else if key == Key::Enter {
                    self.rename(name, field);
                } else if !matches!(key, Key::Escape | Key::Control('c')) {
                    self.mode = Mode::Rename(name, field);
                }
            }
            Mode::NewValue(name, mut field) => {
                if self.edit(&mut field, &key, false, true) {
                    self.mode = Mode::NewValue(name, field);
                } else if key == Key::Enter {
                    self.save_value(name, field);
                } else if !matches!(key, Key::Escape | Key::Control('c')) {
                    self.mode = Mode::NewValue(name, field);
                }
            }
            Mode::ImportFile(mut field) => {
                if key == Key::Tab
                    && let Some(suggestion) =
                        (self.services.import_suggestions)(&field.input.text())
                            .into_iter()
                            .next()
                {
                    // Tab completes the path to the first file suggested.
                    field.input = TextInput::new(&suggestion);
                    self.mode = Mode::ImportFile(field);
                } else if self.edit(&mut field, &key, false, false) {
                    self.mode = Mode::ImportFile(field);
                } else if key == Key::Enter {
                    self.import_file(field);
                } else if !matches!(key, Key::Escape | Key::Control('c')) {
                    self.mode = Mode::ImportFile(field);
                }
            }
            Mode::Scope(name, choice) => self.choose_scope(name, choice, key),
            Mode::Delete(name, delete_focused) => self.confirm_delete(name, delete_focused, key),
            Mode::Settings(state, row) => self.settings(state, row, key),
            Mode::Setup {
                terminals,
                apps,
                focus,
            } => self.setup(terminals, apps, focus, key),
            Mode::Uninstall(focus) => return self.confirm_uninstall(focus, key),
            Mode::Update {
                version,
                install_focused,
                from_settings,
            } => {
                return self.confirm_update(version, install_focused, from_settings, key);
            }
            Mode::Actions(name, focus) => return self.choose_action(name, focus, key),
            Mode::Palette(field, focus) => return self.choose_palette_command(field, focus, key),
            Mode::Profile(form) => self.choose_profile(form, key),
            Mode::Profiles(cursor) => self.profiles_key(cursor, key),
            Mode::ProfileName(renaming, field) => self.profile_name_key(renaming, field, key),
            Mode::DeleteProfile(profile, focused) => self.delete_profile_key(profile, focused, key),
            Mode::PutKey(form) => self.put_key_key(form, key),
            Mode::ExportFile(mut field, from_uninstall) => {
                if self.edit(&mut field, &key, false, false) {
                    self.mode = Mode::ExportFile(field, from_uninstall);
                } else if key == Key::Enter {
                    self.export_file(field, from_uninstall);
                } else if matches!(key, Key::Escape | Key::Control('c')) {
                    self.mode = if from_uninstall {
                        Mode::Uninstall(UninstallPart::Export)
                    } else {
                        Mode::Browse
                    };
                } else {
                    self.mode = Mode::ExportFile(field, from_uninstall);
                }
            }
            Mode::Checks(checks) => {
                if !Self::closes_overlay(&key) {
                    self.mode = Mode::Checks(checks);
                }
            }
            Mode::Help => {
                if !Self::closes_overlay(&key) {
                    self.mode = Mode::Help;
                }
            }
        }
        true
    }

    fn closes_overlay(key: &Key) -> bool {
        matches!(
            key,
            Key::Escape
                | Key::Enter
                | Key::Control('c')
                | Key::Character('q')
                | Key::Character('?')
                | Key::Character('c')
        )
    }

    /// Handles a click. A click on a key selects it and a second click soon after copies it; a
    /// click outside an open dialog closes it, as in any app.
    pub fn click(&mut self, click: Click) -> bool {
        if self.profile_click(click.clone()) {
            return true;
        }
        if self.notice.as_ref().is_some_and(|n| n.tone != Tone::Done) {
            self.notice = None;
        }
        match (click, self.mode.clone()) {
            (Click::Key(key), _) => return self.handle(key),
            (Click::Row(index), Mode::Browse | Mode::Search) => {
                let now = (self.services.now)();
                let is_second = index == self.cursor
                    && self
                        .last_click
                        .is_some_and(|(last, at)| last == index && now - at < 0.5);
                self.mode = Mode::Browse;
                self.cursor = index;
                self.clamp_cursor();
                self.last_click = if is_second { None } else { Some((index, now)) };
                if is_second {
                    self.activate();
                }
            }
            (Click::Search, Mode::Browse) => self.mode = Mode::Search,
            (Click::Part(part), Mode::Add(mut form)) => {
                if let Some(part) = AddPart::from_index(part) {
                    self.move_to(&mut form, part);
                }
            }
            (Click::Option(index), Mode::Add(mut form)) => {
                // The where-it-goes choices are 0 to 2, the profile choices 10 and on.
                if index >= 10 {
                    form.focus = AddPart::Profile;
                    form.profile = index - 10;
                } else {
                    form.focus = AddPart::Scope;
                    form.scope = index;
                }
                self.mode = Mode::Add(form);
            }
            (Click::Option(index), Mode::Scope(name, _)) => self.mode = Mode::Scope(name, index),
            (Click::Part(part), Mode::Settings(state, _)) => {
                if let Some(row) = SettingsRow::from_index(part) {
                    self.mode = Mode::Settings(state, row);
                }
            }
            (Click::Option(index), Mode::Settings(state, _)) => {
                // Options are numbered row by row: 10 × row + choice.
                if let Some(row) = SettingsRow::from_index(index / 10) {
                    self.change(state, row, index % 10);
                }
            }
            (
                Click::Part(part),
                Mode::Setup {
                    terminals, apps, ..
                },
            ) => {
                if let Some(part) = SetupPart::ALL.get(part).copied() {
                    self.mode = Mode::Setup {
                        terminals: if part == SetupPart::Terminals {
                            !terminals
                        } else {
                            terminals
                        },
                        apps: if part == SetupPart::Apps { !apps } else { apps },
                        focus: part,
                    };
                }
            }
            (Click::Part(part), Mode::Actions(name, _)) => {
                if let Some(action) = KeyAction::ALL.get(part).copied() {
                    return self.run(action, name);
                }
            }
            (Click::Part(part), Mode::Browse) if self.rows.is_empty() => {
                // The ways in, listed while there are no keys.
                let parts = self.starter_parts();
                if let Some(chosen) = parts.get(part).cloned() {
                    self.cursor = part;
                    self.choose(chosen);
                }
            }
            (Click::Part(part), Mode::Palette(field, _)) => {
                return self.choose_palette_command(field, part, Key::Enter);
            }
            (Click::Option(index), Mode::Profile(mut form)) => {
                // Options are numbered: 10 × part + choice.
                if index / 10 == ProfilePart::Pick.index() {
                    form.pick = index % 10;
                    form.focus = ProfilePart::Pick;
                } else {
                    form.reach = index % 10;
                    form.focus = ProfilePart::Reach;
                }
                self.mode = Mode::Profile(form);
            }
            (Click::Part(part), Mode::Profile(mut form)) => {
                if part == ProfilePart::Apply.index() {
                    self.apply_profile(form);
                } else {
                    form.focus = ProfilePart::ALL
                        .get(part)
                        .copied()
                        .unwrap_or(ProfilePart::Pick);
                    self.mode = if form.focus == ProfilePart::Cancel {
                        Mode::Browse
                    } else {
                        Mode::Profile(form)
                    };
                }
            }
            (Click::Part(part), Mode::Uninstall(_)) => {
                if part == UninstallPart::Export.index() {
                    self.mode = Mode::ExportFile(Field::default(), true);
                }
            }
            (Click::Nothing, _) if self.is_dialog_open() => self.mode = Mode::Browse,
            _ => {}
        }
        true
    }

    fn browse(&mut self, key: Key) -> bool {
        self.mode = Mode::Browse;
        if self.rows.is_empty() && self.load_error.is_none() {
            // With no keys, the list offers the ways to bring them in.
            match key {
                Key::Up | Key::Character('k') => {
                    self.move_cursor(-1);
                    self.clamp_cursor();
                    return true;
                }
                Key::Down | Key::Character('j') => {
                    self.move_cursor(1);
                    self.clamp_cursor();
                    return true;
                }
                Key::Enter | Key::Character(' ') => {
                    if let Some(part) = self.starter_parts().get(self.cursor).cloned() {
                        self.choose(part);
                    }
                    return true;
                }
                _ => {}
            }
        }
        match key {
            Key::Up | Key::Character('k') => self.move_cursor(-1),
            Key::Down | Key::Character('j') => self.move_cursor(1),
            Key::Home | Key::Character('g') => self.cursor = 0,
            Key::End | Key::Character('G') => {
                self.cursor = self.visible_items().len().saturating_sub(1)
            }
            Key::Left => self.fold(true),
            Key::Right => self.fold(false),
            Key::Character('p') | Key::Character('P') => self.open_profiles(),
            Key::Character('U') => {
                if let Some(newer) = self.newer_version.clone() {
                    self.mode = Mode::Update {
                        version: newer,
                        install_focused: true,
                        from_settings: false,
                    };
                }
            }
            Key::Control('k') => self.mode = Mode::Palette(Field::default(), 0),
            Key::PageUp => self.move_cursor(-(self.page_size as isize)),
            Key::PageDown => self.move_cursor(self.page_size as isize),
            Key::Enter => self.activate(),
            Key::Tab => self.toggle_values(),
            Key::Character(' ') => self.open_actions(),
            Key::Character('a') | Key::Character('n') => self.mode = Mode::Add(AddForm::default()),
            Key::Character('e') => {
                if let Some(row) = self.selected() {
                    self.mode = Mode::NewValue(row.name, Field::default());
                }
            }
            Key::Character('s') => {
                if let Some(row) = self.selected() {
                    let choice = KeyScope::ALL
                        .iter()
                        .position(|s| *s == row.scope)
                        .unwrap_or(0);
                    self.mode = Mode::Scope(row.name, choice);
                }
            }
            Key::Character('r') => {
                if let Some(row) = self.selected() {
                    let field = Field::with(row.name.as_str());
                    self.mode = Mode::Rename(row.name, field);
                }
            }
            Key::Character('d') | Key::Delete | Key::Backspace => {
                if let Some(row) = self.selected() {
                    self.mode = Mode::Delete(row.name, false);
                }
            }
            Key::Character('/') | Key::Control('f') => self.mode = Mode::Search,
            Key::Character('i') => self.mode = Mode::ImportFile(Field::default()),
            Key::Character('x') => self.mode = Mode::ExportFile(Field::default(), false),
            Key::Character('c') => self.mode = Mode::Checks((self.services.checks)()),
            Key::Character(',') | Key::Character('o') => match &self.services.settings {
                Some(settings) => {
                    self.mode = Mode::Settings((settings.load)(), SettingsRow::Terminals)
                }
                None => self.say("Settings aren't available here.", Tone::Problem),
            },
            Key::Character('?') => self.mode = Mode::Help,
            Key::Escape => {
                // Escape backs out of things; it never quits, so pressing it once too often is safe.
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.cursor = 0;
                } else {
                    self.notice = None;
                }
            }
            Key::Character('q') | Key::Control('c') | Key::Control('d') => return false,
            _ => {}
        }
        self.clamp_cursor();
        true
    }

    /// Folds a name's profile keys away under it, or opens them; on a profile key, folding goes
    /// to its name.
    fn fold(&mut self, shut: bool) {
        let Some(base) = self.selected_item().and_then(|item| item.base()) else {
            return;
        };
        if shut {
            self.folded.insert(base.clone());
            if let Some(index) = self.index_of(&base) {
                self.cursor = index;
            }
        } else {
            self.folded.remove(&base);
        }
    }

    /// Enter, or a second click: copies the selected key, or asks for a value when it has none.
    /// On a name with only profile keys, it folds them or opens them.
    fn activate(&mut self) {
        if let Some(ListItem::Group(name)) = self.selected_item() {
            let shut = !self.folded.contains(&name);
            self.fold(shut);
            return;
        }
        let Some(row) = self.selected() else { return };
        if row.place == Place::NoValue {
            self.mode = Mode::NewValue(row.name, Field::default());
        } else {
            self.copy_selected();
        }
    }

    /// Tab shows every value in the list; tab again hides them and lets them go.
    fn toggle_values(&mut self) {
        if self.shown_values.is_none() {
            self.read_values();
            self.say("Values show until you press tab again or quit.", Tone::Done);
        } else {
            self.shown_values = None;
            self.say("Values hidden.", Tone::Done);
        }
    }

    /// Dialogs whose choices the scroll wheel moves through.
    fn scrolls_with_wheel(&self) -> bool {
        matches!(
            self.mode,
            Mode::Scope(..) | Mode::Setup { .. } | Mode::Actions(..) | Mode::Palette(..)
        )
    }

    fn open_actions(&mut self) {
        if let Some(row) = self.selected() {
            self.mode = Mode::Actions(row.name, 0);
        }
    }

    /// Up and down choose, enter runs, and each action's own key works here too.
    fn choose_action(&mut self, name: KeyName, focus: usize, key: Key) -> bool {
        let count = KeyAction::ALL.len();
        match key {
            Key::Escape | Key::Control('c') | Key::Character('q') | Key::Character(' ') => {
                self.mode = Mode::Browse
            }
            Key::Up | Key::BackTab | Key::Character('k') => {
                self.mode = Mode::Actions(name, (focus + count - 1) % count)
            }
            Key::Down | Key::Tab | Key::Character('j') => {
                self.mode = Mode::Actions(name, (focus + 1) % count)
            }
            Key::Enter => return self.run(KeyAction::ALL[focus], name),
            other => {
                if let Some(action) = KeyAction::ALL
                    .iter()
                    .find(|a| a.shortcut() == other && other != Key::Enter)
                {
                    return self.run(*action, name);
                }
                self.mode = Mode::Actions(name, focus);
            }
        }
        true
    }

    /// Runs an action as its key in the list would, on the key it was opened for.
    fn run(&mut self, action: KeyAction, name: KeyName) -> bool {
        self.mode = Mode::Browse;
        if let Some(index) = self.index_of(&name) {
            self.cursor = index;
        }
        self.browse(action.shortcut())
    }

    fn read_values(&mut self) {
        let names: Vec<KeyName> = self
            .rows
            .iter()
            .filter(|r| r.length.is_some())
            .map(|r| r.name.clone())
            .collect();
        let values = self
            .services
            .vault
            .look_up(&names)
            .into_iter()
            .filter_map(|lookup| match lookup.result {
                LookupResult::Found(value) => Some((lookup.name, value)),
                _ => None,
            })
            .collect();
        self.shown_values = Some(values);
    }

    fn search(&mut self, key: Key) {
        match &key {
            Key::Character(character) => self.filter.insert(&character.to_string()),
            Key::Paste(text) => self.filter.insert(&text.replace(['\n', '\r'], "")),
            Key::Up => self.move_cursor(-1),
            Key::Down => self.move_cursor(1),
            Key::Enter | Key::Tab => self.mode = Mode::Browse,
            Key::Escape | Key::Control('c') => {
                self.filter.clear();
                self.mode = Mode::Browse;
            }
            other => {
                self.filter.apply(other, true);
            }
        }
        if matches!(key, Key::Character(_) | Key::Paste(_)) {
            self.cursor = 0;
        }
        self.clamp_cursor();
    }

    /// Applies a typing key to a field. Returns false for enter, escape and other keys that
    /// aren't typing; escape and control-C close the dialog.
    pub(crate) fn edit(
        &mut self,
        field: &mut Field,
        key: &Key,
        is_name: bool,
        is_secret: bool,
    ) -> bool {
        match key {
            Key::Character(character) => {
                let text = character.to_string();
                field.input.insert(&if is_name {
                    name_characters(&text)
                } else {
                    text
                });
            }
            Key::Paste(text) => {
                let text = if is_name {
                    name_characters(text)
                } else {
                    text.replace(['\n', '\r'], "")
                };
                field.input.insert(&text);
            }
            Key::Escape | Key::Control('c') => {
                self.mode = Mode::Browse;
                return false;
            }
            Key::Enter => return false,
            other => {
                // A hidden value can't be seen, so its caret stays at the end.
                if !field.input.apply(other, !is_secret) {
                    return false;
                }
            }
        }
        field.error = None;
        true
    }

    // MARK: - Dialogs

    fn add(&mut self, form: &mut AddForm, key: Key) {
        use AddPart::*;
        let scopes = KeyScope::ALL.len();
        let profiles = self.profile_choices().len() + 1;
        match (&key, form.focus) {
            (Key::Escape | Key::Control('c'), _) | (Key::Enter | Key::Character(' '), Cancel) => {
                self.mode = Mode::Browse;
                return;
            }
            (Key::Control('s'), _) | (Key::Enter | Key::Character(' '), Add) => {
                self.save(form.clone());
                return;
            }
            // Down, tab and enter go to the next part; from the profile, to Add key.
            (Key::Down | Key::Tab | Key::Enter, Name) => self.move_to(form, Value),
            (Key::Down | Key::Tab | Key::Enter, Value) => self.move_to(form, Scope),
            (Key::Down | Key::Tab | Key::Enter, Scope) => self.move_to(form, Profile),
            (Key::Down | Key::Tab | Key::Enter, Profile) => self.move_to(form, Add),
            (Key::Tab, AddPart::Add) => form.focus = Cancel,
            (Key::Tab, Cancel) => form.focus = Name,
            (Key::Up | Key::BackTab, Value) => form.focus = Name,
            (Key::Up | Key::BackTab, Scope) => form.focus = Value,
            (Key::Up | Key::BackTab, Profile) => form.focus = Scope,
            (Key::Up, AddPart::Add | Cancel) | (Key::BackTab, AddPart::Add) => form.focus = Profile,
            (Key::BackTab, Cancel) => form.focus = AddPart::Add,
            (Key::BackTab, Name) => form.focus = Cancel,
            // The buttons sit side by side: left and right move between them.
            (Key::Left | Key::Character('h'), AddPart::Add)
            | (Key::Right | Key::Character('l'), Cancel) => {
                form.focus = if form.focus == AddPart::Add {
                    Cancel
                } else {
                    AddPart::Add
                }
            }
            (
                Key::Left | Key::Right | Key::Character('h') | Key::Character('l'),
                Cancel | AddPart::Add,
            ) => {}
            (Key::Left | Key::Character('h'), Scope) => {
                form.scope = (form.scope + scopes - 1) % scopes
            }
            (Key::Right | Key::Character('l') | Key::Character(' '), Scope) => {
                form.scope = (form.scope + 1) % scopes
            }
            (Key::Character('1'), Scope) => form.scope = 0,
            (Key::Character('2'), Scope) => form.scope = 1,
            (Key::Character('3'), Scope) => form.scope = 2,
            (Key::Left | Key::Character('h'), Profile) => {
                form.profile = (form.profile + profiles - 1) % profiles
            }
            (Key::Right | Key::Character('l') | Key::Character(' '), Profile) => {
                form.profile = (form.profile + 1) % profiles
            }
            (_, Name) => {
                let mut field = form.name.clone();
                self.edit(&mut field, &key, true, false);
                form.name = field;
            }
            (_, Value) => {
                let mut field = form.value.clone();
                self.edit(&mut field, &key, false, true);
                form.value = field;
            }
            _ => {}
        }
        if matches!(self.mode, Mode::Add(_)) {
            self.mode = Mode::Add(form.clone());
        }
    }

    /// Moves to another part of the add dialog, checking the parts left behind first, so a
    /// problem shows under the field it's about.
    fn move_to(&mut self, form: &mut AddForm, part: AddPart) {
        if part > AddPart::Name && form.focus == AddPart::Name && self.check_name(form).is_none() {
            self.mode = Mode::Add(form.clone());
            return;
        }
        if part > AddPart::Value && form.focus == AddPart::Value && self.check_value(form).is_none()
        {
            self.mode = Mode::Add(form.clone());
            return;
        }
        form.focus = part;
        self.mode = Mode::Add(form.clone());
    }

    /// The profile the add dialog saves for, if one is chosen.
    pub fn profile_in_form(&self, form: &AddForm) -> Option<Profile> {
        form.profile
            .checked_sub(1)
            .and_then(|i| self.profile_choices().get(i).cloned())
    }

    /// The name the add dialog saves under: NAME, or NAME_DEV for the dev profile.
    fn check_name(&self, form: &mut AddForm) -> Option<KeyName> {
        let result = (|| {
            let mut name = KeyName::new(&form.name.input.text()).map_err(|e| e.to_string())?;
            if let Some(profile) = self.profile_in_form(form) {
                name = profile.variant(&name).ok_or_else(|| {
                    format!("{name}{} is too long for a key name.", profile.suffix())
                })?;
            }
            if self
                .services
                .vault
                .is_registered(&name)
                .map_err(|e| e.message)?
            {
                return Err(format!("{name} is already in Keynook."));
            }
            Ok(name)
        })();
        match result {
            Ok(name) => Some(name),
            Err(error) => {
                form.name.error = Some(error);
                form.focus = AddPart::Name;
                None
            }
        }
    }

    fn check_value(&self, form: &mut AddForm) -> Option<SecretValue> {
        match SecretValue::new(form.value.input.text().trim()) {
            Ok(value) => Some(value),
            Err(_) => {
                form.value.error = Some("Paste or type the value.".into());
                form.focus = AddPart::Value;
                None
            }
        }
    }

    fn save(&mut self, mut form: AddForm) {
        let Some(name) = self.check_name(&mut form) else {
            form.focus = AddPart::Name;
            self.mode = Mode::Add(form);
            return;
        };
        let Some(value) = self.check_value(&mut form) else {
            self.mode = Mode::Add(form);
            return;
        };
        self.mode = Mode::Browse;
        let scope = KeyScope::ALL[form.scope];
        let added = match self.profile_in_form(&form) {
            Some(profile) => KeyName::new(&form.name.input.text())
                .map_err(|e| KeynookError::new(e.to_string()))
                .and_then(|fills| {
                    self.services
                        .vault
                        .add_to_profile(&fills, &profile, &value, scope)
                        .map(|(key, publication)| {
                            (
                                key.clone(),
                                publication,
                                format!("Added {key}, the {profile} value of {fills}."),
                            )
                        })
                }),
            None => self
                .services
                .vault
                .add(&name, &value, scope)
                .map(|publication| (name.clone(), publication, format!("Added {name}."))),
        };
        match added {
            Ok((key, publication, message)) => {
                self.filter.clear();
                self.reload(Some(key));
                self.report(publication, message);
            }
            Err(error) => self.fail(error),
        }
    }

    fn rename(&mut self, old: KeyName, mut field: Field) {
        let new = match KeyName::new(&field.input.text()) {
            Ok(new) => new,
            Err(error) => {
                field.error = Some(error.to_string());
                self.mode = Mode::Rename(old, field);
                return;
            }
        };
        if new == old {
            self.mode = Mode::Browse;
            return;
        }
        match self.services.vault.is_registered(&new) {
            Ok(true) => {
                field.error = Some(format!("{new} is already in Keynook."));
                self.mode = Mode::Rename(old, field);
                return;
            }
            Err(error) => {
                self.mode = Mode::Browse;
                self.fail(error);
                return;
            }
            Ok(false) => {}
        }
        self.mode = Mode::Browse;
        match self.services.vault.rename(&old, &new) {
            Ok(publication) => {
                self.reload(Some(new.clone()));
                self.report(publication, format!("Renamed {old} to {new}."));
            }
            Err(error) => self.fail(error),
        }
    }

    fn save_value(&mut self, name: KeyName, mut field: Field) {
        let Ok(value) = SecretValue::new(field.input.text().trim()) else {
            field.error = Some("Paste or type the value.".into());
            field.input.clear();
            self.mode = Mode::NewValue(name, field);
            return;
        };
        self.mode = Mode::Browse;
        match self.services.vault.update(&name, &value) {
            Ok(publication) => {
                self.reload(Some(name.clone()));
                self.report(publication, format!("Saved the new value of {name}."));
            }
            Err(error) => self.fail(error),
        }
    }

    fn choose_scope(&mut self, name: KeyName, choice: usize, key: Key) {
        let count = KeyScope::ALL.len();
        let choice = match key {
            Key::Up | Key::Left | Key::BackTab | Key::Character('k') => {
                (choice + count - 1) % count
            }
            Key::Down | Key::Right | Key::Tab | Key::Character('j') => (choice + 1) % count,
            Key::Character('1') => 0,
            Key::Character('2') => 1,
            Key::Character('3') => 2,
            Key::Escape | Key::Control('c') => {
                self.mode = Mode::Browse;
                return;
            }
            Key::Enter => {
                self.mode = Mode::Browse;
                let scope = KeyScope::ALL[choice];
                match self.services.vault.set_scope(scope, &name) {
                    Ok(publication) => {
                        self.reload(Some(name.clone()));
                        let meaning =
                            crate::rows::scope_meaning(scope, name.as_str(), self.gives_apps());
                        self.report(publication, format!("{name} now goes to {meaning}."));
                    }
                    Err(error) => self.fail(error),
                }
                return;
            }
            _ => choice,
        };
        self.mode = Mode::Scope(name, choice);
    }

    /// Up and down pick a setting; left, right, space and enter change it at once, and escape
    /// goes back to the keys.
    fn settings(&mut self, state: SettingsState, row: SettingsRow, key: Key) {
        let rows = SettingsRow::ALL.len();
        let count = row.choices(&state).len();
        let choice = row.choice(&state);
        match key {
            Key::Escape
            | Key::Control('c')
            | Key::Character('q')
            | Key::Character(',')
            | Key::Character('o') => self.mode = Mode::Browse,
            Key::Up | Key::BackTab | Key::Character('k') => {
                let next = SettingsRow::ALL[(row.index() + rows - 1) % rows];
                self.mode = Mode::Settings(state, next);
            }
            Key::Down | Key::Tab | Key::Character('j') => {
                let next = SettingsRow::ALL[(row.index() + 1) % rows];
                self.mode = Mode::Settings(state, next);
            }
            Key::Left | Key::Character('h') => {
                if choice > 0 {
                    self.change(state, row, choice - 1);
                } else {
                    self.mode = Mode::Settings(state, row);
                }
            }
            Key::Right | Key::Character('l') => {
                if choice + 1 < count {
                    self.change(state, row, choice + 1);
                } else {
                    self.mode = Mode::Settings(state, row);
                }
            }
            Key::Enter | Key::Character(' ') => {
                if row == SettingsRow::Uninstall {
                    self.mode = Mode::Uninstall(UninstallPart::Keep);
                } else if row == SettingsRow::CheckUpdates {
                    self.check_for_updates(state);
                } else {
                    self.change(state, row, (choice + 1) % count.max(1));
                }
            }
            _ => self.mode = Mode::Settings(state, row),
        }
    }

    /// Tick or untick a part with space or enter, move with the arrows and tab; Set up applies
    /// both, Not now and escape leave things as they are.
    fn setup(&mut self, mut terminals: bool, mut apps: bool, mut focus: SetupPart, key: Key) {
        let parts = SetupPart::ALL.len();
        match key {
            Key::Escape | Key::Control('c') | Key::Character('q') => {
                return self.finish_setup(false, false);
            }
            Key::Up | Key::BackTab | Key::Character('k') => {
                focus = SetupPart::ALL[(focus.index() + parts - 1) % parts]
            }
            Key::Down | Key::Tab | Key::Character('j') => {
                focus = SetupPart::ALL[(focus.index() + 1) % parts]
            }
            Key::Left | Key::Right | Key::Character('h') | Key::Character('l') => {
                if matches!(focus, SetupPart::NotNow | SetupPart::SetUp) {
                    focus = if focus == SetupPart::NotNow {
                        SetupPart::SetUp
                    } else {
                        SetupPart::NotNow
                    };
                }
            }
            Key::Character(' ') | Key::Enter => match focus {
                SetupPart::Terminals => terminals = !terminals,
                SetupPart::Apps => apps = !apps,
                SetupPart::NotNow => return self.finish_setup(false, false),
                SetupPart::SetUp => return self.finish_setup(terminals, apps),
            },
            Key::Character('y') => return self.finish_setup(terminals, apps),
            _ => {}
        }
        self.mode = Mode::Setup {
            terminals,
            apps,
            focus,
        };
    }

    fn finish_setup(&mut self, terminals: bool, apps: bool) {
        self.mode = Mode::Browse;
        let Some(settings) = &self.services.settings else {
            return;
        };
        let result = (|| {
            // First, so a step that fails doesn't bring the dialog back each time.
            (settings.apply)(SettingsChange::SetupOffered)?;
            if terminals {
                (settings.apply)(SettingsChange::Terminals(true))?;
            }
            if apps {
                (settings.apply)(SettingsChange::OpenAtLogin(true))?;
            }
            Ok::<_, KeynookError>(())
        })();
        if let Err(error) = result {
            return self.fail(error);
        }
        let gives_apps = self.gives_apps();
        match (terminals, apps && gives_apps, apps) {
            (true, true, _) => self.say("Set up. New terminals and the apps you open after login get your keys.", Tone::Done),
            (true, false, _) => self.say("Set up. New terminals get your keys.", Tone::Done),
            (false, true, _) => self.say(
                "Set up. Apps you open after login get your keys, terminal apps included; reopen one after a change.",
                Tone::Done,
            ),
            (false, false, true) => self.say("Set up. New versions install by themselves at each logon.", Tone::Done),
            (false, false, false) => {
                self.say("You can connect terminals and apps any time in Settings (,).", Tone::Info)
            }
        }
    }

    /// One of the ways in that the list offers while there are no keys.
    fn choose(&mut self, part: StarterPart) {
        match part {
            StarterPart::ImportFound(found) => {
                self.mode = Mode::Browse;
                self.import_file(Field::with(&found.path));
            }
            StarterPart::ImportFile => self.mode = Mode::ImportFile(Field::default()),
            StarterPart::AddKey => self.mode = Mode::Add(AddForm::default()),
        }
    }

    // MARK: - Profile and commands

    /// Where a switch made here can reach: the folder when the screen opened in a project.
    pub fn profile_reaches(&self) -> Vec<ProfileReach> {
        if self.profile_view.project.is_none() {
            vec![ProfileReach::Everywhere]
        } else {
            vec![ProfileReach::Folder, ProfileReach::Everywhere]
        }
    }

    /// Left and right change the focused choice; up, down and tab move; enter switches.
    fn choose_profile(&mut self, mut form: ProfileForm, key: Key) {
        let parts = ProfilePart::ALL.len();
        match key {
            Key::Escape | Key::Control('c') | Key::Character('q') => {
                self.leave_profile_form(&form);
                return;
            }
            Key::Up | Key::BackTab | Key::Character('k') => {
                form.focus = ProfilePart::ALL[(form.focus.index() + parts - 1) % parts]
            }
            Key::Down | Key::Tab | Key::Character('j') => {
                form.focus = ProfilePart::ALL[(form.focus.index() + 1) % parts]
            }
            Key::Left | Key::Right | Key::Character('h') | Key::Character('l') => {
                let back = matches!(key, Key::Left | Key::Character('h'));
                match form.focus {
                    ProfilePart::Pick => {
                        let count = self.profile_choices().len() + 1;
                        form.pick = if back {
                            (form.pick + count - 1) % count
                        } else {
                            (form.pick + 1) % count
                        };
                    }
                    ProfilePart::Reach => {
                        let count = self.profile_reaches().len();
                        form.reach = if back {
                            (form.reach + count - 1) % count
                        } else {
                            (form.reach + 1) % count
                        };
                    }
                    ProfilePart::Cancel | ProfilePart::Apply => {
                        form.focus = if form.focus == ProfilePart::Cancel {
                            ProfilePart::Apply
                        } else {
                            ProfilePart::Cancel
                        }
                    }
                }
            }
            Key::Enter | Key::Character(' ') => {
                if form.focus == ProfilePart::Cancel {
                    self.leave_profile_form(&form);
                } else {
                    self.apply_profile(form);
                }
                return;
            }
            _ => {}
        }
        self.mode = Mode::Profile(form);
    }

    /// Back where the switch dialog was opened from.
    fn leave_profile_form(&mut self, form: &ProfileForm) {
        if form.from_page {
            self.open_profiles();
        } else {
            self.mode = Mode::Browse;
        }
    }

    fn apply_profile(&mut self, form: ProfileForm) {
        self.leave_profile_form(&form);
        let page = self.mode.clone();
        let choices = self.profile_choices();
        let profile = form
            .pick
            .checked_sub(1)
            .and_then(|i| choices.get(i).cloned());
        let reaches = self.profile_reaches();
        let reach = reaches
            .get(form.reach)
            .copied()
            .unwrap_or(ProfileReach::Everywhere);
        let Some(switch) = &self.services.switch_profile else {
            return self.say("Switching profiles isn't available here.", Tone::Problem);
        };
        match switch(profile, reach) {
            Ok(message) => {
                self.reload(None);
                if form.from_page {
                    self.open_profiles();
                } else {
                    self.mode = page;
                }
                self.say(message, Tone::Done);
            }
            Err(error) => self.fail(error),
        }
    }

    /// Every action, then every key, whose title contains `text`.
    pub fn palette_commands(&self, text: &str) -> Vec<PaletteCommand> {
        let command = |title: &str, label: &str, key: Key| PaletteCommand {
            title: title.into(),
            label: label.into(),
            run: PaletteRun::Key(key),
        };
        let mut commands = vec![
            command("Add a key", "a", Key::Character('a')),
            command(
                "Profiles: switch, make, rename, delete",
                "p",
                Key::Character('p'),
            ),
            command(
                if self.shown_values.is_none() {
                    "Show every value"
                } else {
                    "Hide values"
                },
                "tab",
                Key::Tab,
            ),
            command("Import keys from a file", "i", Key::Character('i')),
            command("Export keys to a file", "x", Key::Character('x')),
            PaletteCommand {
                title: "Publish keys to apps".into(),
                label: String::new(),
                run: PaletteRun::Publish,
            },
            command("Run the checks", "c", Key::Character('c')),
            command("Settings", ",", Key::Character(',')),
            command("Keys and mouse", "?", Key::Character('?')),
        ];
        if !self.gives_apps() {
            commands.retain(|c| c.title != "Publish keys to apps");
        }
        commands.extend(self.rows.iter().filter(|r| r.length.is_some()).map(|row| {
            PaletteCommand {
                title: format!("Copy {}", row.name),
                label: scope_label(row.scope).into(),
                run: PaletteRun::Copy(row.name.clone()),
            }
        }));
        if text.is_empty() {
            return commands;
        }
        let wanted = text.to_lowercase();
        commands
            .into_iter()
            .filter(|c| c.title.to_lowercase().contains(&wanted))
            .collect()
    }

    /// Typing narrows the commands; up and down choose; enter runs one.
    fn choose_palette_command(&mut self, mut field: Field, mut focus: usize, key: Key) -> bool {
        let commands = self.palette_commands(&field.input.text());
        match key {
            Key::Up | Key::BackTab => focus = focus.saturating_sub(1),
            Key::Down | Key::Tab => focus = (focus + 1).min(commands.len().saturating_sub(1)),
            Key::Enter => {
                self.mode = Mode::Browse;
                let Some(command) = commands.get(focus) else {
                    return true;
                };
                match command.run.clone() {
                    PaletteRun::Key(key) => return self.browse(key),
                    PaletteRun::Publish => self.publish(),
                    PaletteRun::Copy(name) => {
                        self.filter.clear();
                        if let Some(index) = self.index_of(&name) {
                            self.cursor = index;
                        }
                        self.copy_selected();
                    }
                }
                return true;
            }
            other => {
                self.mode = Mode::Palette(field.clone(), focus);
                if !self.edit(&mut field, &other, false, false) {
                    return true;
                }
                focus = 0;
            }
        }
        self.mode = Mode::Palette(field, focus);
        true
    }

    /// Asks for a newer version now, unless the last check already found one, and offers it.
    fn check_for_updates(&mut self, state: SettingsState) {
        let Some(settings) = &self.services.settings else {
            return;
        };
        let Some(check) = &settings.check_for_update else {
            self.mode = Mode::Settings(state, SettingsRow::CheckUpdates);
            return self.say("Checking for updates isn't available here.", Tone::Problem);
        };
        if let Some(newer) = state.newer_version.clone() {
            self.mode = Mode::Update {
                version: newer,
                install_focused: true,
                from_settings: true,
            };
            return;
        }
        match check() {
            Ok(Some(newer)) => {
                self.mode = Mode::Update {
                    version: newer,
                    install_focused: true,
                    from_settings: true,
                }
            }
            Ok(None) => {
                self.mode = Mode::Settings((settings.load)(), SettingsRow::CheckUpdates);
                self.say(
                    format!("Keynook {} is the newest version.", state.version),
                    Tone::Done,
                );
            }
            Err(error) => {
                self.mode = Mode::Settings(state, SettingsRow::CheckUpdates);
                self.fail(error);
            }
        }
    }

    /// Update now is focused, since the dialog only opens when there is something to install.
    /// It closes the screen; the install runs once the terminal is back, then Keynook opens again.
    fn confirm_update(
        &mut self,
        version: String,
        mut install_focused: bool,
        from_settings: bool,
        key: Key,
    ) -> bool {
        match key {
            Key::Escape | Key::Control('c') | Key::Character('q') | Key::Character('n') => {
                match (&self.services.settings, from_settings) {
                    (Some(settings), true) => {
                        self.mode = Mode::Settings((settings.load)(), SettingsRow::CheckUpdates)
                    }
                    _ => {
                        self.mode = Mode::Browse;
                        self.say(
                            "Install it any time from Settings (,) or with keynook update.",
                            Tone::Info,
                        );
                    }
                }
                return true;
            }
            Key::Left
            | Key::Right
            | Key::Tab
            | Key::BackTab
            | Key::Character('h')
            | Key::Character('l') => install_focused = !install_focused,
            Key::Enter | Key::Character(' ') => {
                if !install_focused {
                    return self.confirm_update(version, false, from_settings, Key::Escape);
                }
                self.exit = UiExit::Update(version);
                return false;
            }
            Key::Character('y') | Key::Character('u') => {
                self.exit = UiExit::Update(version);
                return false;
            }
            _ => {}
        }
        self.mode = Mode::Update {
            version,
            install_focused,
            from_settings,
        };
        true
    }

    /// Keep Keynook is focused, so enter on its own never uninstalls.
    fn confirm_uninstall(&mut self, mut focus: UninstallPart, key: Key) -> bool {
        let parts = UninstallPart::ALL.len();
        match key {
            Key::Escape | Key::Control('c') | Key::Character('q') | Key::Character('n') => {
                self.mode = match &self.services.settings {
                    Some(settings) => Mode::Settings((settings.load)(), SettingsRow::Uninstall),
                    None => Mode::Browse,
                };
                return true;
            }
            Key::Left | Key::BackTab | Key::Character('h') => {
                focus = UninstallPart::ALL[(focus.index() + parts - 1) % parts]
            }
            Key::Right | Key::Tab | Key::Character('l') => {
                focus = UninstallPart::ALL[(focus.index() + 1) % parts]
            }
            Key::Character('x') => {
                self.mode = Mode::ExportFile(Field::default(), true);
                return true;
            }
            Key::Enter | Key::Character(' ') => match focus {
                UninstallPart::Keep => return self.confirm_uninstall(focus, Key::Escape),
                UninstallPart::Export => {
                    self.mode = Mode::ExportFile(Field::default(), true);
                    return true;
                }
                UninstallPart::Uninstall => {
                    self.exit = UiExit::Uninstall;
                    return false;
                }
            },
            Key::Character('y') => {
                self.exit = UiExit::Uninstall;
                return false;
            }
            _ => {}
        }
        self.mode = Mode::Uninstall(focus);
        true
    }

    fn change(&mut self, state: SettingsState, row: SettingsRow, choice: usize) {
        let Some(settings) = &self.services.settings else {
            self.mode = Mode::Settings(state, row);
            return;
        };
        if choice == row.choice(&state) {
            self.mode = Mode::Settings(state, row);
            return;
        }
        let Some(change) = row.change(choice, &state) else {
            self.mode = Mode::Settings(state, row);
            return;
        };
        match (settings.apply)(change) {
            Ok(()) => {
                let updated = (settings.load)();
                self.accent = updated.accent;
                let done = row.done(&updated);
                self.mode = Mode::Settings(updated, row);
                self.say(done, Tone::Done);
                if row == SettingsRow::Profile {
                    self.reload(None);
                    if let Some(settings) = &self.services.settings {
                        self.mode = Mode::Settings((settings.load)(), row);
                    }
                }
            }
            Err(error) => {
                self.mode = Mode::Settings((settings.load)(), row);
                self.fail(error);
            }
        }
    }

    fn export_file(&mut self, mut field: Field, from_uninstall: bool) {
        let path = field.input.text().trim().to_owned();
        if path.is_empty() {
            field.error =
                Some("Type the path of the file to write, ending in .env, .json or .csv.".into());
            self.mode = Mode::ExportFile(field, from_uninstall);
            return;
        }
        let Some(export) = &self.services.export else {
            field.error = Some("Exporting isn't available here.".into());
            self.mode = Mode::ExportFile(field, from_uninstall);
            return;
        };
        match export(&path) {
            Ok(count) => {
                self.mode = if from_uninstall {
                    Mode::Uninstall(UninstallPart::Uninstall)
                } else {
                    Mode::Browse
                };
                self.say(
                    format!(
                        "Exported {} to {path}. Values are in plain text there: keep it safe.",
                        count_keys(count)
                    ),
                    Tone::Done,
                );
            }
            Err(error) => {
                field.error = Some(error.message);
                self.mode = Mode::ExportFile(field, from_uninstall);
            }
        }
    }

    fn confirm_delete(&mut self, name: KeyName, delete_focused: bool, key: Key) {
        match key {
            Key::Left | Key::Right | Key::Tab | Key::BackTab => {
                self.mode = Mode::Delete(name, !delete_focused)
            }
            Key::Character('y') | Key::Character('Y') => self.delete(name),
            Key::Enter => {
                if delete_focused {
                    self.delete(name);
                } else {
                    self.mode = Mode::Browse;
                }
            }
            Key::Character('n')
            | Key::Character('N')
            | Key::Escape
            | Key::Control('c')
            | Key::Character('q') => self.mode = Mode::Browse,
            _ => self.mode = Mode::Delete(name, delete_focused),
        }
    }

    fn delete(&mut self, name: KeyName) {
        self.mode = Mode::Browse;
        match self.services.vault.remove(&name) {
            Ok(removal) => {
                self.reload(None);
                match removal.session {
                    Publication::Failed(error) => self.say(
                        format!(
                            "Deleted {name}, but apps may still have it: {}",
                            error.message
                        ),
                        Tone::Problem,
                    ),
                    _ => self.say(format!("Deleted {name}."), Tone::Done),
                }
            }
            Err(error) => self.fail(error),
        }
    }

    fn import_file(&mut self, mut field: Field) {
        let path = field.input.text().trim().to_owned();
        if path.is_empty() {
            field.error = Some("Type the path of a .env file.".into());
            self.mode = Mode::ImportFile(field);
            return;
        }
        let text = match (self.services.read_file)(&path) {
            Ok(text) => text,
            Err(error) => {
                field.error = Some(error.message);
                self.mode = Mode::ImportFile(field);
                return;
            }
        };
        self.mode = Mode::Browse;
        let lines = KeyFileFormat::of(&path).parse(&text);
        match self
            .services
            .vault
            .import_lines(&lines, None, KeyScope::Everywhere, false)
        {
            Ok(report) => {
                self.filter.clear();
                self.reload(report.imported.first().cloned());
                let (text, tone) = import_summary(&report, &path);
                self.say(text, tone);
            }
            Err(error) => self.fail(error),
        }
    }

    fn copy_selected(&mut self) {
        let Some(row) = self.selected() else { return };
        let result = self
            .services
            .vault
            .value(&row.name)
            .and_then(|value| (self.services.copy)(&row.name, &value));
        match result {
            Ok(()) => {
                let seconds = self
                    .services
                    .settings
                    .as_ref()
                    .map_or(45, |s| (s.load)().clipboard_seconds);
                self.say(
                    format!(
                        "Copied {}. The clipboard clears in {seconds} seconds.",
                        row.name
                    ),
                    Tone::Done,
                );
            }
            Err(error) => self.fail(error),
        }
    }

    fn publish(&mut self) {
        if !self.gives_apps() {
            return self.say(
                "Apps don't get keys on this system; terminals and keynook run do.",
                Tone::Info,
            );
        }
        match self.services.vault.publish_all() {
            Ok(results) => {
                self.reload(None);
                let published = results
                    .iter()
                    .filter(|r| r.outcome == Outcome::Published)
                    .count();
                let problems: Vec<_> = results
                    .iter()
                    .filter(|r| matches!(r.outcome, Outcome::Missing | Outcome::Failed(_)))
                    .collect();
                match problems.first() {
                    Some(first) => self.say(
                        format!(
                            "Published {}; {} and {} more had problems.",
                            count_keys(published),
                            first.name,
                            problems.len() - 1
                        ),
                        Tone::Problem,
                    ),
                    None => self.say(
                        format!(
                            "Published {}. Apps you open from now on get them.",
                            count_keys(published)
                        ),
                        Tone::Done,
                    ),
                }
            }
            Err(error) => self.fail(error),
        }
    }

    fn report(&mut self, publication: Publication, done: String) {
        match publication {
            Publication::Failed(error) => self.say(
                format!(
                    "Saved, but apps didn't get it: {} Press p to retry.",
                    error.message
                ),
                Tone::Problem,
            ),
            _ => self.say(done, Tone::Done),
        }
    }
}

/// Key names are uppercase with underscores, so typing gpt-key gives GPT_KEY.
pub fn name_characters(text: &str) -> String {
    text.to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '-' || c == '.' { '_' } else { c })
        .collect()
}

pub fn count_keys(number: usize) -> String {
    if number == 1 {
        "1 key".into()
    } else {
        format!("{number} keys")
    }
}

fn import_summary(report: &ImportReport, path: &str) -> (String, Tone) {
    let mut parts = vec![if report.imported.is_empty() {
        "Nothing new to import".to_owned()
    } else {
        format!("Imported {}", count_keys(report.imported.len()))
    }];
    if !report.already_in_keynook.is_empty() {
        parts.push(format!("{} already here", report.already_in_keynook.len()));
    }
    if !report.skipped.is_empty() {
        parts.push(format!(
            "{} skipped (keynook import {path} --dry-run says why)",
            report.skipped.len()
        ));
    }
    if let Some(failure) = report.failed.first() {
        parts.push(format!(
            "{} failed: {}",
            failure.name, failure.error.message
        ));
    }
    (
        format!("{}.", parts.join(", ")),
        if report.failed.is_empty() {
            Tone::Done
        } else {
            Tone::Problem
        },
    )
}
