//! What a version brings, in the few plain lines a panel has room for. They come from that
//! version's section in CHANGELOG.md, which is also its release notes on GitHub.

use serde::{Deserialize, Serialize};

const LONGEST: usize = 200;
/// What a person has to do is not cut short so soon.
const LONGEST_ACTION: usize = 400;
/// GitHub's copy goes on with how to install, under this heading.
const AFTER: &str = "Install or update";
const ACTION: &str = "Action needed";
const HIGHLIGHTS: &str = "Highlights";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseNotes {
    /// The sentence in bold at the top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// What a person has to do. None when the notes say there is nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The first sentence of each entry, in the notes' order; a large release's highlights alone.
    pub changes: Vec<String>,
}

#[derive(PartialEq)]
enum Kind {
    Paragraph,
    Entry,
    /// An entry under an entry.
    Detail,
}

struct Block<'a> {
    heading: &'a str,
    kind: Kind,
    text: String,
}

impl ReleaseNotes {
    /// The notes of `version` in a whole changelog; none when it has no section for it.
    pub fn of(changelog: &str, version: &str) -> Option<Self> {
        let start = format!("## [{version}]");
        let mut lines = changelog
            .lines()
            .skip_while(|line| !line.starts_with(&start));
        lines.next()?;
        Some(Self::read(
            lines.take_while(|line| !line.starts_with("## ")),
        ))
    }

    /// The notes as a release on GitHub has them.
    pub fn parse(notes: &str) -> Self {
        Self::read(notes.lines())
    }

    fn read<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let mut heading = "";
        let mut blocks: Vec<Block> = Vec::new();
        // Whether the next line goes on with the last block.
        let mut open = false;
        for line in lines {
            let text = line.trim();
            if line.starts_with('#') {
                heading = text.trim_start_matches('#').trim();
                if heading == AFTER {
                    break;
                }
                open = false;
            } else if text.is_empty() || is_link_definition(text) {
                open = false;
            } else if let Some(entry) = text.strip_prefix("- ") {
                blocks.push(Block {
                    heading,
                    kind: if line.starts_with("- ") {
                        Kind::Entry
                    } else {
                        Kind::Detail
                    },
                    text: entry.to_owned(),
                });
                open = true;
            } else if let Some(last) = blocks.last_mut().filter(|_| open) {
                last.text.push(' ');
                last.text.push_str(text);
            } else {
                blocks.push(Block {
                    heading,
                    kind: Kind::Paragraph,
                    text: text.to_owned(),
                });
                open = true;
            }
        }
        let about = blocks
            .first()
            .filter(|block| block.heading.is_empty() && block.kind == Kind::Paragraph)
            .and_then(|block| block.text.strip_prefix("**")?.strip_suffix("**"))
            .map(|text| plain(text, LONGEST))
            .filter(|text| !text.is_empty());
        let action = blocks
            .iter()
            .find(|block| block.heading == ACTION)
            .map(|block| plain(&block.text, LONGEST_ACTION))
            .filter(|text| !text.starts_with("None"));
        let entries = |only: Option<&str>| -> Vec<String> {
            blocks
                .iter()
                .filter(|block| block.kind == Kind::Entry && block.heading != ACTION)
                .filter(|block| only.is_none_or(|only| block.heading == only))
                .map(|block| first_sentence(&block.text))
                .collect()
        };
        let mut changes = entries(Some(HIGHLIGHTS));
        if changes.is_empty() {
            changes = entries(None);
        }
        // The summary of a release with one change says that change already.
        if about.is_some() && changes.len() == 1 {
            changes.clear();
        }
        Self {
            about,
            action,
            changes,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `[1.0.0]: https://…`, as the end of the changelog has them.
fn is_link_definition(text: &str) -> bool {
    text.starts_with('[')
        && text
            .split_once("]: ")
            .is_some_and(|(name, _)| !name.contains(' '))
}

/// The sentence in bold an entry starts with, else its first one.
fn first_sentence(entry: &str) -> String {
    if let Some((bold, _)) = entry
        .strip_prefix("**")
        .and_then(|rest| rest.split_once("**"))
        .filter(|(bold, _)| bold.ends_with(['.', '!', '?']))
    {
        return plain(bold, LONGEST);
    }
    let text = plain(entry, LONGEST);
    let end = text.match_indices(['.', '!', '?']).find(|(at, _)| {
        let rest = &text[at + 1..];
        rest.starts_with(' ') && rest.trim_start().starts_with(char::is_uppercase)
    });
    match end {
        Some((at, _)) => text[..=at].to_owned(),
        None => text,
    }
}

/// Without Markdown, the pull request links at the end and the credits after them, and nothing a
/// terminal would obey.
fn plain(text: &str, most: usize) -> String {
    let mut text = text.to_owned();
    while let Some((start, length)) = text
        .find("<!--")
        .and_then(|start| Some((start, text[start..].find("-->")? + 3)))
    {
        text.replace_range(start..start + length, "");
    }
    if let Some(links) = text.find("([#") {
        text.truncate(links);
    }
    let text: String = unlinked(&text)
        .replace("**", "")
        .chars()
        .filter(|c| !c.is_control() && *c != '`')
        .collect();
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let short: String = text.chars().take(most - 1).collect();
    format!("{short}…")
}

/// `[words](address)` as its words.
fn unlinked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let link = rest[start + 1..]
            .split_once("](")
            .and_then(|(words, after)| {
                let (_, after) = after.split_once(')')?;
                (!words.contains(['[', ']'])).then_some((words, after))
            });
        let (words, after) = link.unwrap_or(("[", &rest[start + 1..]));
        out.push_str(&rest[..start]);
        out.push_str(words);
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "\
# Changelog

## [Unreleased]

- Not out yet.

## [1.1.0] - 2026-12-20

**Two things at once. And `more`.**

### Action needed

Run [the setup](https://example.com) again.

### Added

- **`keynook env-file` serves files.** To tools that
  need them. ([#1](https://example.com/1), reported by @someone in #2)
  - A detail of it.
- **Settings → Updates** has it.

### Fixed

- Version 0.5.1 no longer hides `dev` or [x]. It did before. ([#3](https://example.com/3))

## [1.0.1] - 2026-12-10

**One fix.**

### Action needed

None. This release needs no changes from you.

### Fixed

- One fix, longer.

[Unreleased]: https://example.com
[1.1.0]: https://example.com
";

    #[test]
    fn one_version_reads_as_plain_lines() {
        let notes = ReleaseNotes::of(CHANGELOG, "1.1.0").unwrap();
        assert_eq!(
            notes.about.as_deref(),
            Some("Two things at once. And more.")
        );
        assert_eq!(notes.action.as_deref(), Some("Run the setup again."));
        assert_eq!(
            notes.changes,
            [
                "keynook env-file serves files.",
                "Settings → Updates has it.",
                "Version 0.5.1 no longer hides dev or [x]."
            ]
        );
        let one = ReleaseNotes::of(CHANGELOG, "1.0.1").unwrap();
        assert_eq!(
            (one.about.as_deref(), one.action, one.changes.len()),
            (Some("One fix."), None, 0),
            "a summary of one change is not repeated"
        );
        assert_eq!(ReleaseNotes::of(CHANGELOG, "1.1"), None);
    }

    #[test]
    fn a_release_on_github_reads_the_same_without_how_to_install() {
        let notes = ReleaseNotes::parse(
            "**Keynook now needs macOS 26.**\n\n## Action needed\n\nStay on 2.1.0.\n\n## Changes\n\n- **A.** More.\n- B\n\n## Install or update\n\n- C",
        );
        assert_eq!(notes.about.as_deref(), Some("Keynook now needs macOS 26."));
        assert_eq!(notes.action.as_deref(), Some("Stay on 2.1.0."));
        assert_eq!(notes.changes, ["A.", "B"]);
        assert!(ReleaseNotes::parse("").is_empty());
    }

    #[test]
    fn highlights_stand_for_the_whole_release() {
        let notes = ReleaseNotes::parse("### Highlights\n\n- A\n- B\n\n### Added\n\n- C");
        assert_eq!(notes.changes, ["A", "B"]);
    }

    #[test]
    fn nothing_a_terminal_obeys_gets_through() {
        let notes = ReleaseNotes::parse("**A\u{1b}[31m red one.**\n\n- \u{1b}]0;x\u{7}B\n- C");
        assert_eq!(notes.about.as_deref(), Some("A[31m red one."));
        assert_eq!(notes.changes, ["]0;xB", "C"]);
    }

    /// Every release since 1.0.0 gives a panel something to say, without leftover Markdown.
    #[test]
    fn every_release_of_keynook_can_be_shown() {
        let changelog = include_str!("../../../CHANGELOG.md");
        let versions: Vec<&str> = changelog
            .lines()
            .filter_map(|line| line.strip_prefix("## [")?.split_once(']'))
            .map(|(version, _)| version)
            .filter(|version| crate::updates::is_version(version))
            .collect();
        assert!(versions.len() > 10);
        for version in versions {
            let notes = ReleaseNotes::of(changelog, version).unwrap();
            assert!(!notes.is_empty(), "{version} says nothing");
            for line in notes
                .changes
                .iter()
                .chain(&notes.about)
                .chain(&notes.action)
            {
                assert!(
                    !line.is_empty()
                        && line.chars().count() <= LONGEST_ACTION
                        && !["](", "**", "`"].iter().any(|mark| line.contains(mark)),
                    "{version}: {line}"
                );
            }
        }
    }
}
