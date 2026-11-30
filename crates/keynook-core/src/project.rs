use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::KeyName;
use crate::error::{KeynookError, Result};
use crate::private_files::write_private;
use crate::profile_book::{Member, ProfileBook};

/// A set of values for the same names, such as dev or prod. A key stored as `NAME_PROD` is the
/// prod value of `NAME`, so a program reads `NAME` whichever profile is on.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Profile(String);

impl Profile {
    /// Letters and digits, starting with a letter; read in lowercase.
    pub fn new(raw: &str) -> Result<Self> {
        let lower = raw.to_lowercase();
        let mut characters = lower.chars();
        let valid = characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        if !valid {
            return Err(KeynookError::new(format!(
                "\"{raw}\" isn't a profile name. Use letters and digits, starting with a letter, like dev or prod."
            )));
        }
        Ok(Self(lower))
    }

    /// The profile a project uses when its file names none and nobody chose one.
    pub fn dev() -> Self {
        Self("dev".into())
    }

    /// The other profile the screen offers when a project names none.
    pub fn prod() -> Self {
        Self("prod".into())
    }

    pub fn name(&self) -> &str {
        &self.0
    }

    /// What ends this profile's keys: `_PROD`.
    pub fn suffix(&self) -> String {
        format!("_{}", self.0.to_uppercase())
    }

    /// `NAME_PROD` for `NAME`.
    pub fn variant(&self, name: &KeyName) -> Option<KeyName> {
        KeyName::new(&format!("{name}{}", self.suffix())).ok()
    }

    /// `NAME` for `NAME_PROD`; none for a key that doesn't end in this profile's suffix.
    pub fn base(&self, key: &KeyName) -> Option<KeyName> {
        key.as_str()
            .strip_suffix(&self.suffix())
            .and_then(|base| KeyName::new(base).ok())
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A name one profile reads, and the key that fills it when it isn't `NAME_PROFILE` or `NAME`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectLine {
    pub variable: KeyName,
    pub key: Option<KeyName>,
}

/// A project's `.keynook` file: the names its programs read, never their values, so it can be
/// committed. Names before the first `[profile]` line apply to every profile. Under a profile,
/// `NAME = KEY` fills a name from a key that doesn't follow the `NAME_PROFILE` pattern, and a
/// bare `NAME` is one only that profile reads. The first profile is the default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectFile {
    pub names: Vec<KeyName>,
    pub profiles: Vec<Profile>,
    pub lines: HashMap<Profile, Vec<ProjectLine>>,
}

pub const PROJECT_FILE_NAME: &str = ".keynook";

impl ProjectFile {
    pub fn default_profile(&self) -> Profile {
        self.profiles.first().cloned().unwrap_or_else(Profile::dev)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut file = Self::default();
        let mut current: Option<Profile> = None;
        for (index, raw) in text.split('\n').enumerate() {
            let number = index + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let problem = |message: String| KeynookError::new(format!("Line {number}: {message}"));
            if line.starts_with('[') {
                if !line.ends_with(']') || line.chars().count() <= 2 {
                    return Err(problem("a profile line looks like [dev].".into()));
                }
                let profile = Profile::new(line[1..line.len() - 1].trim())
                    .map_err(|error| problem(error.message))?;
                if file.profiles.contains(&profile) {
                    return Err(problem(format!("[{profile}] is already a profile above.")));
                }
                file.profiles.push(profile.clone());
                file.lines.insert(profile.clone(), Vec::new());
                current = Some(profile);
                continue;
            }
            let name =
                |part: &str| KeyName::new(part.trim()).map_err(|error| problem(error.to_string()));
            let (variable, key) = match line.split_once('=') {
                Some((left, right)) => (name(left)?, Some(name(right)?)),
                None => (name(line)?, None),
            };
            match &current {
                Some(profile) => {
                    let lines = file.lines.entry(profile.clone()).or_default();
                    if lines.iter().any(|l| l.variable == variable) {
                        return Err(problem(format!("{variable} is already in [{profile}].")));
                    }
                    lines.push(ProjectLine { variable, key });
                }
                None => {
                    if key.is_some() {
                        return Err(problem(
                            "NAME = KEY goes under a profile, like [prod], since each profile fills NAME from its own key.".into(),
                        ));
                    }
                    if file.names.contains(&variable) {
                        return Err(problem(format!("{variable} is listed twice.")));
                    }
                    file.names.push(variable);
                }
            }
        }
        Ok(file)
    }

    /// A new file listing `names`, with a profile section for each of `profiles`.
    pub fn starter(names: &[KeyName], profiles: &[Profile]) -> String {
        let mut text = String::from(
            "# Keynook project file: the key names this project reads, never their values. Commit it.\n\
             # With a profile on, such as prod, NAME_PROD fills NAME when you have one, else NAME does.\n\
             # Run keynook project to see what each name gets, and keynook profile prod to switch.\n",
        );
        for name in names {
            text.push_str(&format!("{name}\n"));
        }
        if names.is_empty() {
            text.push_str("# OPENAI_API_KEY\n");
        }
        text.push('\n');
        if profiles.is_empty() {
            text.push_str(
                "# Profiles; the first is the default. NAME = KEY fills a name from another key:\n\
                 # [dev]\n# [prod]\n# DATABASE_URL = NEON_PROD_URL\n",
            );
        } else {
            text.push_str("# The first profile is the default. NAME = KEY under one fills a name from another key.\n");
            let sections: Vec<String> = profiles.iter().map(|p| format!("[{p}]\n")).collect();
            text.push_str(&sections.join("\n"));
        }
        text
    }
}

/// Where a resolved name's key comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A key the person put in the profile for the name, usually `NAME_PROFILE`.
    Variant,
    /// `NAME` itself.
    Same,
    /// A `NAME = KEY` line in the profile's section.
    Line,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionEntry {
    pub variable: KeyName,
    /// None when Keynook has no key for it.
    pub key: Option<KeyName>,
    pub source: Source,
    /// What to add for it: the key the line names, or `NAME_PROFILE`.
    pub wanted: KeyName,
}

/// Which key fills each name for one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub profile: Profile,
    pub entries: Vec<ResolutionEntry>,
}

impl Resolution {
    /// Every key in the profile fills its name. The project's names come next: from their line
    /// in the profile's section, else the profile's key for the name, else `NAME`.
    pub fn new(
        profile: Profile,
        project: Option<&ProjectFile>,
        registered: &[KeyName],
        book: &ProfileBook,
    ) -> Self {
        let known: HashSet<&KeyName> = registered.iter().collect();
        let mut entries: Vec<ResolutionEntry> = Vec::new();
        let mut put = |entry: ResolutionEntry| {
            entries.retain(|e| e.variable != entry.variable);
            entries.push(entry);
        };
        let mut members: Vec<&Member> = book
            .members_of(&profile)
            .filter(|m| known.contains(&m.key))
            .collect();
        members.sort_by(|a, b| a.key.cmp(&b.key));
        for member in members {
            put(ResolutionEntry {
                variable: member.fills.clone(),
                key: Some(member.key.clone()),
                source: Source::Variant,
                wanted: member.key.clone(),
            });
        }
        if let Some(project) = project {
            let empty = Vec::new();
            let lines = project.lines.get(&profile).unwrap_or(&empty);
            let mut variables = project.names.clone();
            for line in lines {
                if !variables.contains(&line.variable) {
                    variables.push(line.variable.clone());
                }
            }
            for variable in variables {
                if let Some(key) = lines
                    .iter()
                    .find(|l| l.variable == variable)
                    .and_then(|l| l.key.clone())
                {
                    put(ResolutionEntry {
                        key: known.contains(&key).then(|| key.clone()),
                        variable,
                        source: Source::Line,
                        wanted: key,
                    });
                } else if let Some(key) = book
                    .key_for(&variable, &profile)
                    .filter(|k| known.contains(k))
                {
                    put(ResolutionEntry {
                        variable,
                        key: Some(key.clone()),
                        source: Source::Variant,
                        wanted: key.clone(),
                    });
                } else {
                    put(ResolutionEntry {
                        key: known.contains(&variable).then(|| variable.clone()),
                        wanted: profile
                            .variant(&variable)
                            .unwrap_or_else(|| variable.clone()),
                        variable,
                        source: Source::Same,
                    });
                }
            }
        }
        Self { profile, entries }
    }
}

/// A `.keynook` file found on disk, with the bytes it held when read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub file: PathBuf,
    pub contents: Vec<u8>,
}

impl Project {
    pub fn directory(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("/"))
    }

    /// SHA-256 of the contents, which an allowed project must still match.
    pub fn digest(&self) -> String {
        Sha256::digest(&self.contents)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    pub fn parsed(&self) -> Result<ProjectFile> {
        let shown = self.file.display();
        let text = std::str::from_utf8(&self.contents)
            .map_err(|_| KeynookError::new(format!("{shown} isn't UTF-8 text.")))?;
        ProjectFile::parse(text).map_err(|error| KeynookError {
            message: format!("{shown}, {}", error.message),
            hint: error.hint,
        })
    }

    /// The `.keynook` in `directory` or the nearest folder above it.
    pub fn find(directory: &Path) -> Option<Self> {
        let start = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
        for folder in start.ancestors() {
            let candidate = folder.join(PROJECT_FILE_NAME);
            // A folder named .keynook has no contents to read, so it doesn't count.
            if candidate.is_file()
                && let Ok(contents) = std::fs::read(&candidate)
            {
                return Some(Self {
                    file: candidate,
                    contents,
                });
            }
        }
        None
    }

    fn key(&self) -> String {
        self.file.to_string_lossy().into_owned()
    }
}

/// One allowed project file: the contents allowed and the profile chosen for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRecord {
    pub digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustStatus {
    Allowed(TrustRecord),
    /// Allowed once, but the file changed since.
    Changed,
    NotAllowed,
}

/// The project files the person allowed, in `projects.json`: the contents they allowed, by
/// path, and the profile they chose for each. A project loads only while its file still
/// matches, so a cloned repository can't ask for keys by itself.
#[derive(Debug, Clone)]
pub struct ProjectTrust {
    pub file: PathBuf,
}

impl ProjectTrust {
    pub fn new(directory: &Path) -> Self {
        Self {
            file: directory.join("projects.json"),
        }
    }

    pub fn load(&self) -> BTreeMap<String, TrustRecord> {
        std::fs::read(&self.file)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn status(&self, project: &Project) -> TrustStatus {
        match self.load().remove(&project.key()) {
            None => TrustStatus::NotAllowed,
            Some(record) if record.digest == project.digest() => TrustStatus::Allowed(record),
            Some(_) => TrustStatus::Changed,
        }
    }

    /// The profile chosen for a project's folder, if any.
    pub fn chosen(&self, project: &Project) -> Option<String> {
        self.load()
            .remove(&project.key())
            .and_then(|record| record.profile)
    }

    /// Allows the file as it is now, keeping the profile chosen before.
    pub fn allow(&self, project: &Project) -> Result<()> {
        self.change(|records| {
            let profile = records.get(&project.key()).and_then(|r| r.profile.clone());
            records.insert(
                project.key(),
                TrustRecord {
                    digest: project.digest(),
                    profile,
                },
            );
        })
    }

    pub fn deny(&self, project: &Project) -> Result<()> {
        self.change(|records| {
            records.remove(&project.key());
        })
    }

    /// Chooses the profile for an allowed project; none goes back to the file's default.
    pub fn choose(&self, profile: Option<&Profile>, project: &Project) -> Result<()> {
        self.change(|records| {
            let digest = records
                .get(&project.key())
                .map(|r| r.digest.clone())
                .unwrap_or_default();
            records.insert(
                project.key(),
                TrustRecord {
                    digest,
                    profile: profile.map(|p| p.name().to_owned()),
                },
            );
        })
    }

    fn change(&self, edit: impl FnOnce(&mut BTreeMap<String, TrustRecord>)) -> Result<()> {
        let mut records = self.load();
        edit(&mut records);
        let save_error = |error: &dyn fmt::Display| {
            KeynookError::new(format!("Couldn't save the allowed projects: {error}"))
        };
        let data = serde_json::to_vec_pretty(&records).map_err(|e| save_error(&e))?;
        write_private(&self.file, &data).map_err(|e| save_error(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    #[test]
    fn profiles_are_lowercase_letters_and_digits() {
        assert_eq!(Profile::new("PROD").unwrap().name(), "prod");
        assert!(
            Profile::new("2nd").is_err()
                && Profile::new("pr-od").is_err()
                && Profile::new("").is_err()
        );
        let prod = Profile::prod();
        assert_eq!(prod.variant(&name("DB_URL")), Some(name("DB_URL_PROD")));
        assert_eq!(prod.base(&name("DB_URL_PROD")), Some(name("DB_URL")));
        assert_eq!(prod.base(&name("DB_URL_DEV")), None);
    }

    #[test]
    fn parses_names_profiles_and_lines() {
        let file = ProjectFile::parse(
            "# Names\nSTRIPE_KEY\nDATABASE_URL # inline\n\n[dev]\n[prod]\nDATABASE_URL = NEON_PROD_URL\nSENTRY_DSN\n",
        )
        .unwrap();
        assert_eq!(file.names, vec![name("STRIPE_KEY"), name("DATABASE_URL")]);
        assert_eq!(file.profiles, vec![Profile::dev(), Profile::prod()]);
        assert_eq!(
            file.lines[&Profile::prod()],
            vec![
                ProjectLine {
                    variable: name("DATABASE_URL"),
                    key: Some(name("NEON_PROD_URL"))
                },
                ProjectLine {
                    variable: name("SENTRY_DSN"),
                    key: None
                },
            ]
        );
        assert_eq!(file.default_profile(), Profile::dev());
    }

    #[test]
    fn explains_bad_lines_by_number() {
        for (text, message) in [
            ("[dev\n", "Line 1: a profile line"),
            ("[dev]\n[dev]\n", "Line 2: [dev] is already"),
            ("A = B\n", "Line 1: NAME = KEY goes under a profile"),
            ("A\nA\n", "Line 2: A is listed twice"),
            ("gh-token\n", "Line 1: \"gh-token\" isn't a valid key name"),
        ] {
            let error = ProjectFile::parse(text).unwrap_err();
            assert!(
                error.message.starts_with(message),
                "{text:?}: {}",
                error.message
            );
        }
    }

    #[test]
    fn resolves_from_the_line_then_the_variant_then_the_name() {
        let file = ProjectFile::parse("A\nB\nC\n[prod]\nC = OTHER\nD\n").unwrap();
        let registered = vec![
            name("A_PROD"),
            name("B"),
            name("OTHER"),
            name("E_PROD"),
            name("B_PROD"),
        ];
        let mut book = ProfileBook::starting(&[], &[]);
        book.put(&name("A_PROD"), &name("A"), &Profile::prod())
            .unwrap();
        book.put(&name("E_PROD"), &name("E"), &Profile::prod())
            .unwrap();
        // B_PROD ends like a prod key, but nobody put it in prod, so B fills B.
        let resolution = Resolution::new(Profile::prod(), Some(&file), &registered, &book);
        let shown: Vec<(String, Option<String>, Source)> = resolution
            .entries
            .iter()
            .map(|e| {
                (
                    e.variable.to_string(),
                    e.key.as_ref().map(ToString::to_string),
                    e.source,
                )
            })
            .collect();
        assert_eq!(
            shown,
            vec![
                ("E".into(), Some("E_PROD".into()), Source::Variant),
                ("A".into(), Some("A_PROD".into()), Source::Variant),
                ("B".into(), Some("B".into()), Source::Same),
                ("C".into(), Some("OTHER".into()), Source::Line),
                ("D".into(), None, Source::Same),
            ]
        );
        assert_eq!(resolution.entries.last().unwrap().wanted, name("D_PROD"));
    }

    #[test]
    fn finds_the_nearest_file_and_trusts_only_unchanged_contents() {
        let directory = tempfile::tempdir().unwrap();
        let project_dir = directory.path().join("app");
        std::fs::create_dir_all(project_dir.join("src/deep")).unwrap();
        std::fs::write(project_dir.join(".keynook"), "A\n").unwrap();
        let project = Project::find(&project_dir.join("src/deep")).unwrap();
        assert_eq!(project.file, project_dir.join(".keynook"));
        assert!(Project::find(directory.path()).is_none());

        let trust = ProjectTrust::new(&directory.path().join("config"));
        assert_eq!(trust.status(&project), TrustStatus::NotAllowed);
        trust.allow(&project).unwrap();
        trust.choose(Some(&Profile::prod()), &project).unwrap();
        assert!(
            matches!(trust.status(&project), TrustStatus::Allowed(r) if r.profile.as_deref() == Some("prod"))
        );
        std::fs::write(project_dir.join(".keynook"), "A\nB\n").unwrap();
        let changed = Project::find(&project_dir).unwrap();
        assert_eq!(trust.status(&changed), TrustStatus::Changed);
        trust.allow(&changed).unwrap();
        assert_eq!(trust.chosen(&changed).as_deref(), Some("prod"));
        trust.deny(&changed).unwrap();
        assert_eq!(trust.status(&changed), TrustStatus::NotAllowed);
    }

    #[test]
    fn the_starter_parses() {
        let text = ProjectFile::starter(&[name("A")], &[Profile::dev(), Profile::prod()]);
        let file = ProjectFile::parse(&text).unwrap();
        assert_eq!(file.names, vec![name("A")]);
        assert_eq!(file.profiles.len(), 2);
        assert!(
            ProjectFile::parse(&ProjectFile::starter(&[], &[]))
                .unwrap()
                .names
                .is_empty()
        );
    }
}
