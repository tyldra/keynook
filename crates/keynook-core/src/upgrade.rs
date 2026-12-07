//! Cleaning up after older versions, as part of every update.
//!
//! Each version records itself in `version` in Keynook's folder. When the program running
//! is newer than that, every step below runs: each removes what some older version
//! left that this one no longer uses, and does nothing when there is nothing left. The
//! record is written only when every step worked, so a failed step runs again next time.
//! A new version that stops using something adds a step here.

use std::collections::BTreeSet;

use crate::KeyName;
use crate::legacy::{self, Moved};
use crate::paths::KeynookEnvironment;
use crate::platform::command::CommandRunner;
use crate::updates::is_newer;

pub const VERSION_FILE: &str = "version";

/// What the steps need.
pub struct Upgrade<'a> {
    pub environment: &'a KeynookEnvironment,
    pub version: &'a str,
    pub zdotdir: Option<&'a str>,
    pub runner: &'a dyn CommandRunner,
}

impl Upgrade<'_> {
    /// Whether the data was last cleaned up by an older version, or never. One small file
    /// read.
    pub fn due(&self) -> bool {
        let file = self.environment.config_directory.join(VERSION_FILE);
        std::fs::read_to_string(file).map_or(true, |text| is_newer(self.version, text.trim()))
    }

    /// Runs every step. `stored` gives the keys in the store, read only when a step needs
    /// them.
    pub fn run(&self, stored: impl FnOnce() -> BTreeSet<KeyName>) -> Moved {
        let mut moved = Moved::default();

        // Everything in legacy::RETIRED, after moving what is still needed.
        let leftovers = legacy::find(self.environment, self.zdotdir);
        if !leftovers.is_empty() {
            let step = legacy::migrate(self.environment, &leftovers, &stored(), self.runner);
            moved.done.extend(step.done);
            moved.problems.extend(step.problems);
        }

        if moved.problems.is_empty() {
            let folder = &self.environment.config_directory;
            let written = std::fs::create_dir_all(folder).and_then(|()| {
                std::fs::write(folder.join(VERSION_FILE), format!("{}\n", self.version))
            });
            if let Err(error) = written {
                moved
                    .problems
                    .push(format!("Couldn't record the version: {error}"));
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::command::ScriptedRunner;

    #[test]
    fn runs_once_per_version_and_again_after_an_update() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let runner = ScriptedRunner::default();
        let upgrade = |version| Upgrade {
            environment: &environment,
            version,
            zdotdir: None,
            runner: &runner,
        };
        assert!(upgrade("1.0.0").due());
        assert!(upgrade("1.0.0").run(BTreeSet::new).problems.is_empty());
        assert!(!upgrade("1.0.0").due());
        assert!(upgrade("1.0.1").due());
        assert!(
            !upgrade("0.9.0").due(),
            "an older copy leaves newer data alone"
        );
    }
}
