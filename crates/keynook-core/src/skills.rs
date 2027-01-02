//! The agent skill: a `keynook` folder with `SKILL.md`, which tells coding agents to use
//! Keynook, and the reference files it points to, installed only for the agents on this
//! machine.
//!
//! When the shared folder `~/.agents/skills` exists (or an installed agent reads only
//! that), the skill is written there once and agents that don't read it get a link to it.
//! Otherwise it goes in the first installed agent's own folder and the others link to that.
//! No folder is made for an agent that isn't installed. Everything written is recorded, so
//! uninstall removes exactly that, and nothing Keynook didn't write is replaced.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{KeynookError, Result};
use crate::private_files::write_private;

/// The skill's files, by their path in its folder; `SKILL.md` first.
pub const FILES: [(&str, &str); 4] = [
    ("SKILL.md", include_str!("skill/SKILL.md")),
    (
        "references/running.md",
        include_str!("skill/references/running.md"),
    ),
    (
        "references/managing.md",
        include_str!("skill/references/managing.md"),
    ),
    (
        "references/troubleshooting.md",
        include_str!("skill/references/troubleshooting.md"),
    ),
];
pub const SKILL: &str = FILES[0].1;
/// The folder of reference files, which Keynook owns whole.
const REFERENCES: &str = "references";
const MARK: &str = "<!-- written by keynook";
const NAME: &str = "keynook";

/// A coding agent and where it reads skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agent {
    pub name: &'static str,
    /// The folder, under home, whose presence shows it is installed.
    pub marker: &'static str,
    /// Its own skills folder, under home.
    pub skills: &'static str,
    /// Whether it also reads `~/.agents/skills`.
    pub reads_shared: bool,
}

pub const SHARED: &str = ".agents/skills";

/// From each tool's documentation, December 2026.
pub const AGENTS: [Agent; 11] = [
    Agent {
        name: "Claude Code",
        marker: ".claude",
        skills: ".claude/skills",
        reads_shared: false,
    },
    Agent {
        name: "Codex",
        marker: ".codex",
        skills: SHARED,
        reads_shared: true,
    },
    Agent {
        name: "Cursor",
        marker: ".cursor",
        skills: ".cursor/skills",
        reads_shared: true,
    },
    Agent {
        name: "Gemini CLI",
        marker: ".gemini",
        skills: ".gemini/skills",
        reads_shared: true,
    },
    Agent {
        name: "GitHub Copilot CLI",
        marker: ".copilot",
        skills: ".copilot/skills",
        reads_shared: true,
    },
    Agent {
        name: "OpenCode",
        marker: ".config/opencode",
        skills: ".config/opencode/skills",
        reads_shared: true,
    },
    Agent {
        name: "Windsurf",
        marker: ".config/devin",
        skills: ".config/devin/skills",
        reads_shared: true,
    },
    Agent {
        name: "Amp",
        marker: ".config/amp",
        skills: ".config/amp/skills",
        reads_shared: true,
    },
    Agent {
        name: "Goose",
        marker: ".config/goose",
        skills: SHARED,
        reads_shared: true,
    },
    Agent {
        name: "Cline",
        marker: ".cline",
        skills: ".cline/skills",
        reads_shared: false,
    },
    Agent {
        name: "Kiro",
        marker: ".kiro",
        skills: ".kiro/skills",
        reads_shared: false,
    },
];

/// What was written, saved as `skills.json` in Keynook's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The folder holding `SKILL.md`.
    pub skill: Option<PathBuf>,
    /// Links (or copies, on Windows) that point at it.
    #[serde(default)]
    pub links: Vec<PathBuf>,
}

/// One line of what happened, for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Wrote {
        path: PathBuf,
        agents: Vec<&'static str>,
    },
    Linked {
        path: PathBuf,
        agent: &'static str,
    },
    /// A `keynook` skill Keynook didn't write is there already.
    Skipped {
        path: PathBuf,
        agent: &'static str,
    },
    NoAgents,
}

/// How the installed skill compares with this version's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Never set up, or removed since.
    Missing,
    Current,
    /// Written by an older version.
    Outdated,
    /// A keynook skill someone else wrote, which Keynook leaves alone.
    Theirs,
}

pub struct Installer {
    pub home: PathBuf,
    pub record_file: PathBuf,
}

impl Installer {
    pub fn new(home: &Path, config_directory: &Path) -> Self {
        Self {
            home: home.to_owned(),
            record_file: config_directory.join("skills.json"),
        }
    }

    pub fn installed(&self) -> Vec<Agent> {
        AGENTS
            .iter()
            .copied()
            .filter(|agent| self.home.join(agent.marker).is_dir())
            .collect()
    }

    pub fn record(&self) -> Record {
        std::fs::read(&self.record_file)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn save(&self, record: &Record) -> Result<()> {
        let mut data = serde_json::to_vec_pretty(record)
            .map_err(|error| KeynookError::new(format!("Couldn't save skills.json: {error}")))?;
        data.push(b'\n');
        write_private(&self.record_file, &data)
            .map_err(|error| KeynookError::new(format!("Couldn't save skills.json: {error}")))
    }

    /// Writes or refreshes the skill for every installed agent.
    pub fn install(&self) -> Result<Vec<Outcome>> {
        let agents = self.installed();
        if agents.is_empty() {
            return Ok(vec![Outcome::NoAgents]);
        }
        let shared = self.home.join(SHARED);
        let use_shared = shared.is_dir() || agents.iter().any(|a| a.skills == SHARED);
        let primary_folder = if use_shared {
            shared.clone()
        } else {
            self.home.join(agents[0].skills)
        };
        let primary = primary_folder.join(NAME);
        let mut record = self.record();
        let mut outcomes = Vec::new();

        if is_foreign(&primary) {
            let agent = if use_shared {
                "agents that read ~/.agents/skills"
            } else {
                agents[0].name
            };
            return Ok(vec![Outcome::Skipped {
                path: primary,
                agent,
            }]);
        }
        write_skill(&primary)?;
        // Where the skill was before, as when ~/.agents/skills appeared since: still Keynook's
        // to refresh and remove.
        if let Some(before) = record.skill.replace(primary.clone())
            && before != primary
            && !is_foreign(&before)
            && before.join("SKILL.md").exists()
        {
            record.links.push(before);
        }
        let linked = self.link_others(&primary, &agents, use_shared, &mut record, &mut outcomes);
        record.links.sort();
        record.links.dedup();
        // Also when a link failed, so uninstall knows what was made before it.
        self.save(&record)?;
        linked?;
        Ok(outcomes)
    }

    /// Links the agents that don't read `primary` to it, adding each link to `record`.
    fn link_others(
        &self,
        primary: &Path,
        agents: &[Agent],
        use_shared: bool,
        record: &mut Record,
        outcomes: &mut Vec<Outcome>,
    ) -> Result<()> {
        let served: Vec<&'static str> = agents
            .iter()
            .filter(|a| {
                let folder = self.home.join(a.skills);
                folder.join(NAME) == primary || (use_shared && a.reads_shared)
            })
            .map(|a| a.name)
            .collect();
        outcomes.push(Outcome::Wrote {
            path: primary.to_owned(),
            agents: served.clone(),
        });

        for agent in agents.iter().filter(|a| !served.contains(&a.name)) {
            let place = self.home.join(agent.skills).join(NAME);
            if place.exists() || place.symlink_metadata().is_ok() {
                if points_to(&place, primary)
                    || (!is_foreign(&place) && place.join("SKILL.md").exists())
                {
                    record.links.push(place.clone());
                    // A copy, as on Windows, rather than a link.
                    if !place.is_symlink() {
                        write_skill(&place)?;
                    }
                    outcomes.push(Outcome::Linked {
                        path: place,
                        agent: agent.name,
                    });
                    continue;
                }
                if is_foreign(&place) || place.symlink_metadata().is_ok() {
                    outcomes.push(Outcome::Skipped {
                        path: place,
                        agent: agent.name,
                    });
                    continue;
                }
            }
            link(primary, &place)?;
            record.links.push(place.clone());
            outcomes.push(Outcome::Linked {
                path: place,
                agent: agent.name,
            });
        }
        Ok(())
    }

    /// Whether the skill `install` recorded is this version's.
    pub fn state(&self) -> State {
        let Some(folder) = self.record().skill else {
            return State::Missing;
        };
        match std::fs::read_to_string(folder.join("SKILL.md")) {
            Err(_) => State::Missing,
            Ok(text) if text == SKILL && is_current(&folder) => State::Current,
            Ok(text) if text.contains(MARK) => State::Outdated,
            Ok(_) => State::Theirs,
        }
    }

    /// Brings what an older version wrote up to this version's skill: the skill and, on
    /// Windows, its copies. Sets nothing up for agents that don't have it yet; that is
    /// `install`'s job. Says whether anything changed.
    pub fn refresh(&self) -> Result<bool> {
        let record = self.record();
        let mut changed = false;
        for folder in record.skill.iter().chain(&record.links) {
            // A link on macOS and Linux reads the skill it points at, refreshed already.
            if let Ok(text) = std::fs::read_to_string(folder.join("SKILL.md"))
                && text.contains(MARK)
                && !is_current(folder)
            {
                write_skill(folder)?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Removes what `install` recorded, and only that. Returns the paths removed.
    pub fn uninstall(&self) -> Result<Vec<PathBuf>> {
        let record = self.record();
        let mut removed = Vec::new();
        for place in &record.links {
            let Ok(metadata) = place.symlink_metadata() else {
                continue;
            };
            let result = if metadata.file_type().is_symlink() {
                std::fs::remove_file(place)
            } else if !is_foreign(place) {
                std::fs::remove_dir_all(place)
            } else {
                continue;
            };
            result.map_err(|error| {
                KeynookError::new(format!("Couldn't remove {}: {error}", place.display()))
            })?;
            removed.push(place.clone());
        }
        if let Some(skill) = &record.skill
            && skill.join("SKILL.md").exists()
            && !is_foreign(skill)
        {
            std::fs::remove_dir_all(skill).map_err(|error| {
                KeynookError::new(format!("Couldn't remove {}: {error}", skill.display()))
            })?;
            removed.push(skill.clone());
        }
        let _ = std::fs::remove_file(&self.record_file);
        Ok(removed)
    }
}

/// A `keynook` skill folder whose SKILL.md Keynook didn't write.
fn is_foreign(folder: &Path) -> bool {
    match std::fs::read_to_string(folder.join("SKILL.md")) {
        Ok(text) => !text.contains(MARK),
        Err(_) => {
            folder.symlink_metadata().is_ok_and(|m| m.is_dir())
                && folder.read_dir().is_ok_and(|mut d| d.next().is_some())
        }
    }
}

fn points_to(link: &Path, target: &Path) -> bool {
    std::fs::read_link(link).is_ok_and(|to| to == target)
}

/// Whether every file of this version's skill is in `folder` as written, and nothing else
/// among its references.
fn is_current(folder: &Path) -> bool {
    let files_match = FILES.iter().all(|(path, text)| {
        std::fs::read_to_string(folder.join(path)).is_ok_and(|found| found == *text)
    });
    let references = std::fs::read_dir(folder.join(REFERENCES))
        .map(|entries| entries.count())
        .unwrap_or(0);
    let expected = FILES
        .iter()
        .filter(|(path, _)| path.starts_with(REFERENCES))
        .count();
    files_match && references == expected
}

/// Writes this version's skill into `folder`, which Keynook owns: its references are
/// replaced whole, so a file an older version had doesn't linger.
fn write_skill(folder: &Path) -> Result<()> {
    let failed = |error: std::io::Error| {
        KeynookError::new(format!("Couldn't write {}: {error}", folder.display()))
    };
    let references = folder.join(REFERENCES);
    if references.symlink_metadata().is_ok() {
        std::fs::remove_dir_all(&references).map_err(failed)?;
    }
    for (path, text) in FILES {
        let file = folder.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        std::fs::write(&file, text).map_err(failed)?;
    }
    Ok(())
}

/// A link on macOS and Linux; a copy on Windows, where links need developer mode.
fn link(target: &Path, place: &Path) -> Result<()> {
    if let Some(parent) = place.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            KeynookError::new(format!("Couldn't create {}: {error}", parent.display()))
        })?;
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, place).map_err(|error| {
            KeynookError::new(format!("Couldn't link {}: {error}", place.display()))
        })
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        write_skill(place)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn installer(home: &Path) -> Installer {
        Installer::new(home, &home.join(".config/keynook"))
    }

    #[test]
    fn nothing_without_agents() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            installer(home.path()).install().unwrap(),
            vec![Outcome::NoAgents]
        );
        assert!(!home.path().join(".claude").exists());
    }

    #[test]
    fn shared_folder_holds_it_and_agents_that_dont_read_it_link() {
        let home = tempfile::tempdir().unwrap();
        for folder in [".agents/skills", ".claude", ".cursor"] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        let installer = installer(home.path());
        let outcomes = installer.install().unwrap();
        let primary = home.path().join(".agents/skills/keynook");
        for (path, text) in FILES {
            assert_eq!(
                std::fs::read_to_string(primary.join(path)).unwrap(),
                text,
                "{path}"
            );
        }
        assert_eq!(
            std::fs::read_link(home.path().join(".claude/skills/keynook")).unwrap(),
            primary
        );
        assert!(
            !home.path().join(".cursor/skills").exists(),
            "cursor reads the shared folder"
        );
        assert!(
            !home.path().join(".gemini").exists(),
            "not installed, nothing made"
        );
        assert!(matches!(&outcomes[0], Outcome::Wrote { agents, .. } if agents == &vec!["Cursor"]));
        // Running again changes nothing and keeps one link.
        installer.install().unwrap();
        assert_eq!(installer.record().links.len(), 1);
        let removed = installer.uninstall().unwrap();
        assert_eq!(removed.len(), 2);
        assert!(!primary.exists() && home.path().join(".claude/skills").exists());
    }

    #[test]
    fn without_the_shared_folder_the_first_agent_holds_it() {
        let home = tempfile::tempdir().unwrap();
        for folder in [".claude", ".cline"] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        installer(home.path()).install().unwrap();
        let primary = home.path().join(".claude/skills/keynook");
        assert!(primary.join("SKILL.md").exists());
        assert_eq!(
            std::fs::read_link(home.path().join(".cline/skills/keynook")).unwrap(),
            primary
        );
        assert!(!home.path().join(".agents").exists());
    }

    #[test]
    fn a_skill_that_moved_to_the_shared_folder_leaves_no_copy_behind() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".cursor")).unwrap();
        let installer = installer(home.path());
        installer.install().unwrap();
        let before = home.path().join(".cursor/skills/keynook");
        assert!(before.join("SKILL.md").exists());

        std::fs::create_dir_all(home.path().join(".agents/skills")).unwrap();
        installer.install().unwrap();
        let removed = installer.uninstall().unwrap();
        assert_eq!(removed.len(), 2);
        assert!(!before.exists());
        assert!(!home.path().join(".agents/skills/keynook").exists());
    }

    #[test]
    fn what_was_made_before_a_link_failed_is_still_uninstalled() {
        let home = tempfile::tempdir().unwrap();
        for folder in [".agents/skills", ".claude"] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        // A file where the skills folder goes: no link can be made in it.
        std::fs::write(home.path().join(".claude/skills"), "").unwrap();
        let installer = installer(home.path());
        assert!(installer.install().is_err());
        installer.uninstall().unwrap();
        assert!(!home.path().join(".agents/skills/keynook").exists());
    }

    #[test]
    fn an_older_skill_is_refreshed_and_one_they_wrote_is_not() {
        let home = tempfile::tempdir().unwrap();
        let installer = installer(home.path());
        assert_eq!(installer.state(), State::Missing);
        assert!(
            !installer.refresh().unwrap(),
            "nothing set up, nothing written"
        );
        assert!(!home.path().join(".claude").exists());
        for folder in [".agents/skills", ".claude"] {
            std::fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        installer.install().unwrap();
        assert_eq!(installer.state(), State::Current);
        let skill = home.path().join(".agents/skills/keynook/SKILL.md");
        std::fs::write(
            &skill,
            "<!-- written by keynook 1.0 -->
old",
        )
        .unwrap();
        assert_eq!(installer.state(), State::Outdated);
        assert!(installer.refresh().unwrap());
        assert_eq!(std::fs::read_to_string(&skill).unwrap(), SKILL);
        assert!(!installer.refresh().unwrap(), "already current");
        // A reference file gone, or one an older version had, makes it outdated too.
        let folder = home.path().join(".agents/skills/keynook");
        std::fs::remove_file(folder.join("references/running.md")).unwrap();
        std::fs::write(folder.join("references/old.md"), "old").unwrap();
        assert_eq!(installer.state(), State::Outdated);
        assert!(installer.refresh().unwrap());
        assert_eq!(installer.state(), State::Current);
        assert!(folder.join("references/running.md").exists());
        assert!(!folder.join("references/old.md").exists());
        std::fs::write(&skill, "mine").unwrap();
        assert_eq!(installer.state(), State::Theirs);
        assert!(!installer.refresh().unwrap());
        assert_eq!(std::fs::read_to_string(&skill).unwrap(), "mine");
    }

    #[test]
    fn never_replaces_a_skill_it_didnt_write() {
        let home = tempfile::tempdir().unwrap();
        let theirs = home.path().join(".claude/skills/keynook");
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::write(theirs.join("SKILL.md"), "mine").unwrap();
        let outcomes = installer(home.path()).install().unwrap();
        assert!(matches!(outcomes[0], Outcome::Skipped { .. }));
        assert_eq!(
            std::fs::read_to_string(theirs.join("SKILL.md")).unwrap(),
            "mine"
        );
        installer(home.path()).uninstall().unwrap();
        assert!(theirs.join("SKILL.md").exists());
    }
}
