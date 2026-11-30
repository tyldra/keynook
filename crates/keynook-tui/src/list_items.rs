use std::collections::{BTreeSet, HashMap};

use keynook_core::KeyName;
use keynook_core::project::Profile;

use crate::rows::KeyRow;

/// Where the profile that's on was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    /// `keynook profile NAME --here`, for this terminal only.
    Terminal,
    /// `keynook profile NAME` in the project's folder.
    Folder,
    /// `keynook profile NAME --global`, or Profile everywhere in Settings.
    Everywhere,
    /// The project file's first profile, since nothing chose one.
    FileDefault,
}

/// The profile on where the screen opened, and the project there, as the header and the detail
/// panel show them. The keynook command works it out; the screen only shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileView {
    pub profile: Option<Profile>,
    pub source: Option<ProfileSource>,
    /// The project's folder name, when the screen opened inside an allowed project.
    pub project: Option<String>,
    /// The profiles the project declares; empty for none, or outside a project.
    pub profiles: Vec<Profile>,
    /// The names the project reads and the keys its lines name, for "Used by".
    pub uses: BTreeSet<KeyName>,
}

impl ProfileView {
    /// The profiles to offer: the project's, or dev and prod.
    pub fn choices(&self) -> Vec<Profile> {
        if self.profiles.is_empty() {
            vec![Profile::dev(), Profile::prod()]
        } else {
            self.profiles.clone()
        }
    }

    /// Where the profile was chosen, in a few words for the header.
    pub fn source_words(&self) -> &'static str {
        match self.source {
            Some(ProfileSource::Terminal) => "this terminal",
            Some(ProfileSource::Folder) => "this folder",
            Some(ProfileSource::Everywhere) => "everywhere",
            Some(ProfileSource::FileDefault) => "the default",
            None => "",
        }
    }
}

/// How far a profile switch made in the screen reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileReach {
    /// Every terminal in the project's folder.
    Folder,
    /// Every terminal in any folder, and the apps opened from now on.
    Everywhere,
}

/// One line of the key list: a key, a name whose profile keys sit under it, or one of those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListItem {
    /// A key of its own; `has_profiles` says whether profile keys sit under it.
    Key { row: KeyRow, has_profiles: bool },
    /// A name with profile keys but no key of its own, like DATABASE_URL over DATABASE_URL_DEV.
    Group(KeyName),
    /// NAME_DEV under NAME; `last` draws the tree's corner.
    Variant {
        row: KeyRow,
        profile: Profile,
        last: bool,
    },
}

impl ListItem {
    /// The key this line stands for, if any; a group has none.
    pub fn row(&self) -> Option<&KeyRow> {
        match self {
            Self::Key { row, .. } | Self::Variant { row, .. } => Some(row),
            Self::Group(_) => None,
        }
    }

    /// The name the line shows first: the key's, or the group's.
    pub fn name(&self) -> &KeyName {
        match self {
            Self::Key { row, .. } | Self::Variant { row, .. } => &row.name,
            Self::Group(name) => name,
        }
    }

    /// The name whose profile keys this line belongs to: itself for a key or a group.
    pub fn base(&self) -> Option<KeyName> {
        match self {
            Self::Key { row, has_profiles } => has_profiles.then(|| row.name.clone()),
            Self::Group(name) => Some(name.clone()),
            Self::Variant { row, profile, .. } => profile.base(&row.name),
        }
    }
}

/// Puts each NAME_PROFILE key under NAME, in the order the first of them appears. `profiles`
/// are the suffixes that count; `folded` names show without their profile keys; `matching`
/// keeps names that contain it, with every key of a group that has one.
pub fn list_items(
    rows: &[KeyRow],
    profiles: &[Profile],
    folded: &BTreeSet<KeyName>,
    matching: &str,
) -> Vec<ListItem> {
    let mut variants: HashMap<KeyName, Vec<(KeyRow, Profile)>> = HashMap::new();
    let mut base_of: HashMap<KeyName, KeyName> = HashMap::new();
    for row in rows {
        for profile in profiles {
            if let Some(base) = profile.base(&row.name) {
                variants
                    .entry(base.clone())
                    .or_default()
                    .push((row.clone(), profile.clone()));
                base_of.insert(row.name.clone(), base);
                break;
            }
        }
    }
    let by_name: HashMap<&KeyName, &KeyRow> = rows.iter().map(|r| (&r.name, r)).collect();
    let order: Vec<&str> = profiles.iter().map(Profile::name).collect();
    let text = matching.to_lowercase();
    let matches = |name: &KeyName| text.is_empty() || name.as_str().to_lowercase().contains(&text);
    let mut items = Vec::new();
    let mut placed: BTreeSet<KeyName> = BTreeSet::new();
    for row in rows {
        let base = base_of
            .get(&row.name)
            .cloned()
            .unwrap_or_else(|| row.name.clone());
        if !placed.insert(base.clone()) {
            continue;
        }
        let mut members = variants.get(&base).cloned().unwrap_or_default();
        members.sort_by_key(|(_, p)| order.iter().position(|o| *o == p.name()).unwrap_or(0));
        let own = by_name.get(&base);
        let mut names = vec![base.clone()];
        names.extend(members.iter().map(|(r, _)| r.name.clone()));
        if !names.iter().any(matches) {
            continue;
        }
        match own {
            Some(own) => items.push(ListItem::Key {
                row: (*own).clone(),
                has_profiles: !members.is_empty(),
            }),
            None => items.push(ListItem::Group(base.clone())),
        }
        if folded.contains(&base) {
            continue;
        }
        let count = members.len();
        for (index, (row, profile)) in members.into_iter().enumerate() {
            items.push(ListItem::Variant {
                row,
                profile,
                last: index == count - 1,
            });
        }
    }
    items
}
