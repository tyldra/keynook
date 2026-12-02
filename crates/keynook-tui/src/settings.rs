use keynook_core::preferences::{Accent, CLIPBOARD_CHOICES};

/// What the settings page shows, read fresh each time it opens or changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsState {
    /// The shell's startup file loads Keynook, so new terminals get the keys.
    pub terminals: bool,
    /// That startup file, as shown to people, like ~/.zshrc.
    pub shell_file: String,
    /// The login item is installed: apps opened after login get the keys.
    pub open_at_login: bool,
    /// A copy that can installs new versions by itself.
    pub automatic_updates: bool,
    /// Why this copy doesn't update by itself; none when it can.
    pub no_automatic_updates: Option<String>,
    pub clipboard_seconds: u32,
    /// The shell running keynook loads the shell integration.
    pub shell_ready: bool,
    pub version: String,
    /// A newer version known from the last update check.
    pub newer_version: Option<String>,
    pub key_count: usize,
    pub accent: Accent,
    /// The profile on everywhere; none for none.
    pub profile: Option<String>,
    /// The person's profiles, which Settings offers to turn on everywhere.
    pub profiles: Vec<String>,
    /// Whether this system gives apps keys (not on Windows).
    pub gives_apps: bool,
}

impl SettingsState {
    pub fn new(version: &str) -> Self {
        Self {
            terminals: false,
            shell_file: "~/.zshrc".into(),
            open_at_login: false,
            automatic_updates: true,
            no_automatic_updates: None,
            clipboard_seconds: 45,
            shell_ready: false,
            version: version.into(),
            newer_version: None,
            key_count: 0,
            accent: Accent::Terminal,
            profile: None,
            profiles: vec!["dev".into(), "prod".into()],
            gives_apps: true,
        }
    }
}

/// One change made in settings or the setup dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsChange {
    Terminals(bool),
    OpenAtLogin(bool),
    AutomaticUpdates(bool),
    ClipboardSeconds(u32),
    Accent(Accent),
    /// The profile on everywhere, or none for none.
    Profile(Option<String>),
    /// The setup dialog was answered, either way; it doesn't open by itself again.
    SetupOffered,
    /// The update dialog opened by itself for this version; it doesn't again for the same one.
    UpdateOffered(String),
}

type Load = Box<dyn Fn() -> SettingsState>;
type Apply = Box<dyn Fn(SettingsChange) -> Result<(), keynook_core::KeynookError>>;
type Check = Box<dyn Fn() -> Result<Option<String>, keynook_core::KeynookError>>;

/// How the screen reads and changes settings; the keynook command supplies the real ones.
pub struct SettingsAccess {
    pub load: Load,
    pub apply: Apply,
    /// Asks for the newest release now; returns its version when it's newer than this one.
    pub check_for_update: Option<Check>,
}

/// Why the full-screen view closed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UiExit {
    #[default]
    Quit,
    /// Uninstall was confirmed; it runs once the terminal is back to normal.
    Uninstall,
    /// Update now was pressed for this version; it installs once the terminal is back to normal.
    Update(String),
}

/// A row of the settings page, in the order it shows them: a choice, or one of the two buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsRow {
    Terminals,
    OpenAtLogin,
    Profile,
    Clipboard,
    Accent,
    AutomaticUpdates,
    CheckUpdates,
    Uninstall,
}

impl SettingsRow {
    pub const ALL: [SettingsRow; 8] = [
        Self::Terminals,
        Self::OpenAtLogin,
        Self::Profile,
        Self::Clipboard,
        Self::Accent,
        Self::AutomaticUpdates,
        Self::CheckUpdates,
        Self::Uninstall,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|r| *r == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// The rows drawn as buttons below the choices.
    pub fn is_button(self) -> bool {
        matches!(self, Self::CheckUpdates | Self::Uninstall)
    }

    pub fn title(self, state: &SettingsState) -> &'static str {
        match self {
            Self::Terminals => "Terminals",
            Self::OpenAtLogin if state.gives_apps => "Open at login",
            Self::OpenAtLogin => "Run at logon",
            Self::AutomaticUpdates => "Automatic updates",
            Self::Clipboard => "Clear clipboard after",
            Self::Profile => "Profile everywhere",
            Self::Accent => "Accent colour",
            Self::CheckUpdates => "Check for updates",
            Self::Uninstall => "Uninstall Keynook…",
        }
    }

    pub fn choices(self, state: &SettingsState) -> Vec<String> {
        match self {
            Self::Terminals | Self::OpenAtLogin | Self::AutomaticUpdates => {
                vec!["on".into(), "off".into()]
            }
            Self::Clipboard => CLIPBOARD_CHOICES.iter().map(|s| format!("{s} s")).collect(),
            Self::Profile => std::iter::once("off".to_owned())
                .chain(state.profiles.iter().cloned())
                .collect(),
            Self::Accent => Accent::ALL.iter().map(|a| a.raw().to_owned()).collect(),
            Self::CheckUpdates | Self::Uninstall => Vec::new(),
        }
    }

    pub fn choice(self, state: &SettingsState) -> usize {
        let on_off = |on: bool| if on { 0 } else { 1 };
        match self {
            Self::Terminals => on_off(state.terminals),
            Self::OpenAtLogin => on_off(state.open_at_login),
            Self::AutomaticUpdates => on_off(state.automatic_updates),
            Self::Clipboard => CLIPBOARD_CHOICES
                .iter()
                .position(|s| *s == state.clipboard_seconds)
                .unwrap_or(2),
            Self::Profile => {
                let wanted = state.profile.as_deref().unwrap_or("off");
                self.choices(state)
                    .iter()
                    .position(|p| p == wanted)
                    .unwrap_or(0)
            }
            Self::Accent => Accent::ALL
                .iter()
                .position(|a| *a == state.accent)
                .unwrap_or(0),
            Self::CheckUpdates | Self::Uninstall => 0,
        }
    }

    pub fn change(self, choice: usize, state: &SettingsState) -> Option<SettingsChange> {
        Some(match self {
            Self::Terminals => SettingsChange::Terminals(choice == 0),
            Self::OpenAtLogin => SettingsChange::OpenAtLogin(choice == 0),
            Self::AutomaticUpdates => SettingsChange::AutomaticUpdates(choice == 0),
            Self::Clipboard => SettingsChange::ClipboardSeconds(*CLIPBOARD_CHOICES.get(choice)?),
            Self::Profile => SettingsChange::Profile(match choice {
                0 => None,
                n => Some(state.profiles.get(n - 1)?.clone()),
            }),
            Self::Accent => SettingsChange::Accent(*Accent::ALL.get(choice)?),
            Self::CheckUpdates | Self::Uninstall => return None,
        })
    }

    pub fn meaning(self, state: &SettingsState) -> String {
        let file = &state.shell_file;
        match self {
            Self::Terminals => match (state.terminals, state.open_at_login && state.gives_apps) {
                (true, _) => format!("New terminals get your keys, from a marked line Keynook keeps in {file}."),
                (false, true) => format!(
                    "{file} is untouched. Terminal apps you open after login still get keys that go everywhere, through Open at login; reopen one after a change. Keys for shells only need this on."
                ),
                (false, false) => format!("Terminals don't get your keys. On adds one marked line to {file}."),
            },
            Self::OpenAtLogin if !state.gives_apps && state.no_automatic_updates.is_some() => {
                "At each logon, Keynook looks for a new version. Apps don't get keys on Windows.".into()
            }
            Self::OpenAtLogin if !state.gives_apps => {
                "At each logon, Keynook also installs a new version when automatic updates are on. Apps don't get keys on Windows.".into()
            }
            Self::OpenAtLogin => {
                if state.open_at_login {
                    "At each login, Keynook gives your keys to the apps you open. It runs once and exits.".into()
                } else {
                    "Apps get your keys only after you press p or run keynook publish.".into()
                }
            }
            Self::AutomaticUpdates if let Some(reason) = &state.no_automatic_updates => {
                format!("{reason} Keynook tells you when a new version is out.")
            }
            Self::AutomaticUpdates if state.automatic_updates => {
                "New versions install by themselves, and Keynook says so.".into()
            }
            Self::AutomaticUpdates => "Keynook tells you when a new version is out.".into(),
            Self::Clipboard => format!("A copied value leaves the clipboard after {} seconds.", state.clipboard_seconds),
            Self::Profile => match &state.profile {
                Some(profile) if state.gives_apps => format!(
                    "Every terminal, and the apps you open, get NAME from NAME_{} when you have one. Reopen apps that are open. A project or terminal that chose its own profile keeps it.",
                    profile.to_uppercase()
                ),
                Some(profile) => format!(
                    "Every terminal gets NAME from NAME_{} when you have one. A project or terminal that chose its own profile keeps it.",
                    profile.to_uppercase()
                ),
                None => "Every key goes by its own name. A project or a terminal can still choose a profile.".into(),
            },
            Self::Accent => {
                if state.accent == Accent::Terminal {
                    "The selection, focus and highlights use your terminal's own cyan.".into()
                } else {
                    format!(
                        "The selection, focus and highlights use {}, made readable on your terminal's background.",
                        state.accent.raw()
                    )
                }
            }
            Self::CheckUpdates => match &state.newer_version {
                Some(newer) => format!("Keynook {newer} is out. Press enter to install it."),
                None => format!("Asks GitHub whether a version newer than {} is out.", state.version),
            },
            Self::Uninstall => {
                "Removes everything Keynook added or changed, your keys included, and the program itself.".into()
            }
        }
    }

    /// What the notice says after the change.
    pub fn done(self, state: &SettingsState) -> String {
        let on_off = |on: bool| if on { "on" } else { "off" };
        match self {
            Self::Terminals => {
                if state.terminals {
                    "Terminals on. New terminals get your keys.".into()
                } else {
                    format!("Terminals off: {} is back.", state.shell_file)
                }
            }
            Self::OpenAtLogin => format!(
                "{} {}.",
                Self::OpenAtLogin.title(state),
                on_off(state.open_at_login)
            ),
            Self::AutomaticUpdates => {
                format!("Automatic updates {}.", on_off(state.automatic_updates))
            }
            Self::Clipboard => format!(
                "The clipboard clears after {} seconds.",
                state.clipboard_seconds
            ),
            Self::Profile => match &state.profile {
                Some(profile) if state.gives_apps => {
                    format!("Profile {profile} on everywhere. Reopen apps to give them its values.")
                }
                Some(profile) => format!("Profile {profile} on everywhere."),
                None if state.gives_apps => {
                    "No profile everywhere. Reopen apps to give them the plain keys.".into()
                }
                None => "No profile everywhere.".into(),
            },
            Self::Accent => format!("Accent colour: {}.", state.accent.raw()),
            Self::CheckUpdates | Self::Uninstall => String::new(),
        }
    }
}

/// The parts of the setup dialog, in focus order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupPart {
    Terminals,
    Apps,
    NotNow,
    SetUp,
}

impl SetupPart {
    pub const ALL: [SetupPart; 4] = [Self::Terminals, Self::Apps, Self::NotNow, Self::SetUp];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// Keys written in plain text in a shell startup file, which the starter offers to import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundKeys {
    /// As shown, like ~/.zshrc.
    pub file: String,
    /// The path import reads.
    pub path: String,
    pub count: usize,
}

/// The ways to bring keys in that the list offers while there are none, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarterPart {
    ImportFound(FoundKeys),
    AddKey,
    ImportFile,
}

impl StarterPart {
    pub fn title(&self) -> String {
        match self {
            Self::ImportFound(found) => {
                let keys = if found.count == 1 {
                    "the key".into()
                } else {
                    format!("the {} keys", found.count)
                };
                format!("Import {keys} in {}", found.file)
            }
            Self::ImportFile => "Import a .env, .json or .csv file".into(),
            Self::AddKey => "Add a key".into(),
        }
    }

    pub fn meaning(&self) -> String {
        match self {
            Self::ImportFound(found) => {
                let them = if found.count == 1 { "it" } else { "them" };
                format!("It sets {them} in plain text; importing moves {them} to the secret store.")
            }
            Self::ImportFile => "From a project, a password manager export or a backup.".into(),
            Self::AddKey => "Type or paste a name and its value.".into(),
        }
    }
}

/// The parts of the uninstall dialog, in focus order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallPart {
    Keep,
    Export,
    Uninstall,
}

impl UninstallPart {
    pub const ALL: [UninstallPart; 3] = [Self::Keep, Self::Export, Self::Uninstall];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}
