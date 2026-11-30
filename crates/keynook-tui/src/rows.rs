use keynook_core::vault::{KeyStatus, SessionState, Stored};
use keynook_core::{KeyName, KeyScope};

use crate::style::Style;

/// Where the key is now, compared with where its scope says it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    ShellsAndApps,
    AppsOutOfDate,
    NotInAppsYet,
    /// Every shell, on a system that gives apps no keys.
    EveryShell,
    ShellsOnly,
    OnDemand,
    StillInApps,
    NoValue,
    Unreadable,
    AppsUnknown,
}

/// One key as the screen shows it. It holds what a person may see of the value, never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    pub name: KeyName,
    pub scope: KeyScope,
    /// The last four characters, for values long enough that they give little away.
    pub ending: Option<String>,
    pub length: Option<usize>,
    pub place: Place,
}

impl KeyRow {
    pub fn new(status: &KeyStatus) -> Self {
        let (length, ending) = match &status.stored {
            Stored::Found(hint) => (
                Some(hint.length),
                hint.ending.as_ref().map(|e| format!("…{e}")),
            ),
            _ => (None, None),
        };
        let place = match (&status.stored, &status.session, status.scope) {
            (Stored::Missing, _, _) => Place::NoValue,
            (Stored::Failed(_), _, _) => Place::Unreadable,
            (_, SessionState::Unknown(_), _) => Place::AppsUnknown,
            (_, SessionState::Unavailable, KeyScope::Everywhere) => Place::EveryShell,
            (_, SessionState::Current, KeyScope::Everywhere) => Place::ShellsAndApps,
            (_, SessionState::Stale, KeyScope::Everywhere) => Place::AppsOutOfDate,
            (_, SessionState::Absent, KeyScope::Everywhere) => Place::NotInAppsYet,
            _ if status.needs_publish() => Place::StillInApps,
            (_, _, KeyScope::Shells) => Place::ShellsOnly,
            (_, _, KeyScope::OnDemand) => Place::OnDemand,
        };
        Self {
            name: status.name.clone(),
            scope: status.scope,
            ending,
            length,
            place,
        }
    }

    /// The symbol, words and styles for the "goes to" column: where the key goes, or what's
    /// wrong, always in words beside the symbol.
    pub fn status(&self) -> (&'static str, &'static str, Style, Style) {
        match self.place {
            Place::ShellsAndApps => ("●", "everywhere", Style::NONE, Style::ACCENT),
            Place::EveryShell => ("●", "every shell", Style::NONE, Style::ACCENT),
            Place::AppsOutOfDate => ("●", "old in apps", Style::WARN, Style::WARN),
            Place::NotInAppsYet => ("●", "not in apps yet", Style::WARN, Style::WARN),
            Place::ShellsOnly => ("◐", "shells", Style::QUIET, Style::QUIET),
            Place::OnDemand => ("○", "on demand", Style::QUIET, Style::QUIET),
            Place::StillInApps => ("●", "still in apps", Style::WARN, Style::WARN),
            Place::NoValue => ("×", "no value", Style::BAD, Style::BAD),
            Place::Unreadable => ("×", "unreadable", Style::BAD, Style::BAD),
            Place::AppsUnknown => ("○", "apps unknown", Style::WARN, Style::WARN),
        }
    }

    /// Whether the key needs something done: a value, a publish or a check.
    pub fn is_problem(&self) -> bool {
        !matches!(
            self.place,
            Place::ShellsAndApps | Place::EveryShell | Place::ShellsOnly | Place::OnDemand
        )
    }

    /// One sentence about the selected key: what it reaches, and the key that fixes a problem.
    pub fn explanation(&self) -> String {
        match self.place {
            Place::ShellsAndApps => {
                "Every new terminal, and every app you open from now on, gets it.".into()
            }
            Place::EveryShell => {
                "Every new terminal gets it. Apps don't get keys on this system.".into()
            }
            Place::AppsOutOfDate => {
                "Apps have an older value. Press p to publish the current one.".into()
            }
            Place::NotInAppsYet => "Apps don't have it yet. Press p to publish.".into(),
            Place::ShellsOnly => "New terminals get it. Apps never do.".into(),
            Place::OnDemand => format!(
                "Only a command that names it gets it: keynook run --only {} -- …",
                self.name
            ),
            Place::StillInApps => {
                "Its scope keeps it out of apps, but the session still has it. Press p.".into()
            }
            Place::NoValue => "The secret store has no value for it. Press e to set one.".into(),
            Place::Unreadable => {
                "The secret store wouldn't return its value. Press c to run the checks.".into()
            }
            Place::AppsUnknown => {
                "Couldn't read the login session. Press c to run the checks.".into()
            }
        }
    }
}

/// ● everywhere, ◐ shells, ○ on demand: the shape says how far the key reaches.
pub fn scope_symbol(scope: KeyScope) -> &'static str {
    match scope {
        KeyScope::Everywhere => "●",
        KeyScope::Shells => "◐",
        KeyScope::OnDemand => "○",
    }
}

pub fn scope_label(scope: KeyScope) -> &'static str {
    match scope {
        KeyScope::Everywhere => "everywhere",
        KeyScope::Shells => "shells",
        KeyScope::OnDemand => "on demand",
    }
}

/// Where the scope sends a key, as words that follow "goes to". `name` fills in the command
/// for an on-demand key; `apps` says whether this system gives apps keys.
pub fn scope_meaning(scope: KeyScope, name: &str, apps: bool) -> String {
    match scope {
        KeyScope::Everywhere if apps => {
            "every new terminal, and every app you open from now on, like your editor".into()
        }
        KeyScope::Everywhere => "every new terminal; apps don't get keys on this system".into(),
        KeyScope::Shells if apps => "new terminals only; apps like your editor never get it".into(),
        KeyScope::Shells => "new terminals only".into(),
        KeyScope::OnDemand => format!("only a command you start with keynook run --only {name}"),
    }
}
