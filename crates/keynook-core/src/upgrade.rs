//! Cleaning up after older versions, as part of every update.
//!
//! Each version records itself in `version` in Keynook's folder. When the program running
//! is newer than that, every step below runs: each removes what some older version
//! left that this one no longer uses, and does nothing when there is nothing left. Then
//! what Keynook wrote for the person (the agent skill, the shared keys' startup blocks and
//! login item) is brought up to this version's text. The
//! record is written only when every step worked, so a failed step runs again next time.
//! A new version that stops using something adds a step here.

use std::collections::BTreeSet;

use crate::KeyName;
use crate::legacy::{self, Moved};
use crate::paths::KeynookEnvironment;
use crate::platform::command::CommandRunner;
use crate::updates::is_newer;

pub const VERSION_FILE: &str = "version";

/// The first version whose approval starts off. Someone who used an older one, where it
/// started on, and never changed it, keeps it on.
pub const APPROVAL_OFF_SINCE: &str = "1.1.0";

/// What the steps need.
pub struct Upgrade<'a> {
    pub environment: &'a KeynookEnvironment,
    pub version: &'a str,
    pub zdotdir: Option<&'a str>,
    /// This program, for the login item.
    pub executable: &'a str,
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

        // Approval started on before APPROVAL_OFF_SINCE: keep it on for whoever used such a
        // version without saving settings, so an update never stops asking unannounced.
        let folder = &self.environment.config_directory;
        let recorded = std::fs::read_to_string(folder.join(VERSION_FILE)).ok();
        let settings = crate::settings::SettingsFile::new(folder);
        if recorded.is_some_and(|text| is_newer(APPROVAL_OFF_SINCE, text.trim()))
            && !settings.file.exists()
        {
            let kept = crate::settings::Settings {
                approval: true,
                ..Default::default()
            };
            if let Err(error) = settings.save(&kept) {
                moved
                    .problems
                    .push(format!("Couldn't keep approval on: {}", error.message));
            }
        }

        // Everything in legacy::RETIRED, after moving what is still needed.
        let leftovers = legacy::find(self.environment, self.zdotdir);
        if !leftovers.is_empty() {
            let step = legacy::migrate(self.environment, &leftovers, &stored(), self.runner);
            moved.done.extend(step.done);
            moved.problems.extend(step.problems);
        }

        // What Keynook wrote for the person, brought up to this version: the agent skill, the
        // shared keys' startup blocks and the login item.
        let skills = crate::skills::Installer::new(&self.environment.home, folder);
        match skills.refresh() {
            Ok(true) => moved
                .done
                .push("Updated the keynook skill for your coding agents".into()),
            Ok(false) => {}
            Err(error) => moved.problems.push(format!(
                "Couldn't update the agent skill: {}",
                error.message
            )),
        }
        moved.problems.extend(crate::shared::refresh(
            self.environment,
            self.zdotdir,
            self.executable,
        ));
        // The .env file server, started again so it runs this version.
        let may_change_home = !self.environment.is_preview() || self.environment.home_is_stand_in();
        let service = crate::env_files::service_file(self.environment).filter(|f| f.exists());
        if may_change_home && service.is_some() {
            let launcher = crate::shared::login_launcher(self.environment, self.executable);
            if let Err(error) =
                crate::env_files::start_service(self.environment, &launcher, self.runner, true)
            {
                moved.problems.push(error.message);
            }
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
    fn an_update_from_a_version_that_asked_keeps_asking() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let runner = ScriptedRunner::default();
        let upgrade = |version| Upgrade {
            environment: &environment,
            version,
            zdotdir: None,
            executable: "keynook",
            runner: &runner,
        };
        let settings = crate::settings::SettingsFile::new(&environment.config_directory);
        // A new install starts with approval off.
        upgrade(APPROVAL_OFF_SINCE).run(BTreeSet::new);
        assert!(!settings.load().approval);
        // Someone who used 1.0.0 and never saved settings keeps it on.
        std::fs::remove_dir_all(&environment.config_directory).unwrap();
        upgrade("1.0.0").run(BTreeSet::new);
        upgrade(APPROVAL_OFF_SINCE).run(BTreeSet::new);
        assert!(settings.load().approval);
        // Saved settings are theirs, whatever they say.
        std::fs::remove_dir_all(&environment.config_directory).unwrap();
        upgrade("1.0.0").run(BTreeSet::new);
        let mut off = settings.load();
        off.approval = false;
        settings.save(&off).unwrap();
        upgrade(APPROVAL_OFF_SINCE).run(BTreeSet::new);
        assert!(!settings.load().approval);
    }

    #[test]
    fn an_update_brings_the_skill_and_the_startup_block_up_to_date() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let runner = ScriptedRunner::default();
        let upgrade = |version| Upgrade {
            environment: &environment,
            version,
            zdotdir: None,
            executable: "keynook",
            runner: &runner,
        };
        upgrade("1.0.0").run(BTreeSet::new);
        std::fs::create_dir_all(home.path().join(".claude")).unwrap();
        let skills = crate::skills::Installer::new(home.path(), &environment.config_directory);
        skills.install().unwrap();
        let skill = home.path().join(".claude/skills/keynook/SKILL.md");
        std::fs::write(
            &skill,
            "<!-- written by keynook 1.0 -->
old",
        )
        .unwrap();
        let zshrc = home.path().join(".zshrc");
        let old_block = format!(
            "{}
old line
{}
",
            crate::shared::BEGIN,
            crate::shared::END
        );
        std::fs::write(
            &zshrc,
            format!(
                "export EDITOR=vim
{old_block}"
            ),
        )
        .unwrap();
        let bashrc = home.path().join(".bashrc");
        std::fs::write(
            &bashrc,
            "alias ll=ls
",
        )
        .unwrap();

        let moved = upgrade("1.0.1").run(BTreeSet::new);
        assert!(moved.problems.is_empty(), "{:?}", moved.problems);
        assert_eq!(
            std::fs::read_to_string(&skill).unwrap(),
            crate::skills::SKILL
        );
        let zsh = std::fs::read_to_string(&zshrc).unwrap();
        assert!(
            zsh.starts_with(
                "export EDITOR=vim
"
            ),
            "{zsh}"
        );
        assert!(!zsh.contains("old line"), "{zsh}");
        assert!(
            zsh.contains(&crate::shared::block_for(
                crate::shared::Shell::Zsh,
                "keynook",
                &environment
            )),
            "{zsh}"
        );
        assert_eq!(
            std::fs::read_to_string(&bashrc).unwrap(),
            "alias ll=ls\n",
            "a file without the block is left alone"
        );
    }

    #[test]
    fn runs_once_per_version_and_again_after_an_update() {
        let home = tempfile::tempdir().unwrap();
        let environment = KeynookEnvironment::new(|_| None, home.path().to_owned());
        let runner = ScriptedRunner::default();
        let upgrade = |version| Upgrade {
            environment: &environment,
            version,
            zdotdir: None,
            executable: "keynook",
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
