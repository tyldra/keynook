use std::fmt;
use std::str::FromStr;

/// Where a key's value goes without being asked for by name.
///
/// The narrower the scope, the fewer programs hold the value: an app, and every program it
/// starts, can read its whole environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KeyScope {
    /// Every shell, and every app opened from now on. The default.
    #[default]
    Everywhere,
    /// Shells only. The value never enters the login session, so apps don't get it.
    Shells,
    /// Nowhere by itself: only a command that names the key, such as
    /// `keynook run --only NAME`, gets it.
    OnDemand,
}

impl KeyScope {
    pub const ALL: [KeyScope; 3] = [KeyScope::Everywhere, KeyScope::Shells, KeyScope::OnDemand];

    /// The word the registry file and the commands use.
    pub fn raw(self) -> &'static str {
        match self {
            Self::Everywhere => "everywhere",
            Self::Shells => "shells",
            Self::OnDemand => "on-demand",
        }
    }

    pub fn reaches_shells(self) -> bool {
        self != Self::OnDemand
    }

    pub fn reaches_apps(self) -> bool {
        self == Self::Everywhere
    }
}

impl FromStr for KeyScope {
    type Err = ();

    fn from_str(raw: &str) -> Result<Self, ()> {
        Self::ALL
            .into_iter()
            .find(|scope| scope.raw() == raw)
            .ok_or(())
    }
}

impl fmt::Display for KeyScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.raw())
    }
}
