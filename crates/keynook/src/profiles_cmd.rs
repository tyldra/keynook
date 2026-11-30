use keynook_core::project::Profile;
use keynook_core::{KeyName, KeynookError};

use crate::context::{Context, key_name};
use crate::terminal::{self, Style, out};
use crate::{Failure, Outcome};

/// Make, rename and delete your profiles, and choose which keys are in each.
///
///   keynook profiles                          each profile and the names its keys fill
///   keynook profiles new staging              make a profile
///   keynook profiles rename dev local         rename one; its keys stay in it
///   keynook profiles delete staging           delete one; its keys stay, as keys of their own
///   keynook profiles put KEY PROFILE          make KEY that profile's value of a name
///   keynook profiles take KEY                 take KEY out of its profile
///
/// A key is in a profile only when you put it there, or add it with keynook add NAME --profile.
/// Its name alone never puts it in one: API_KEY_DEV is a key of its own until you say otherwise.
/// Switch the profile that's on with keynook profile.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct ProfilesCommand {
    #[command(subcommand)]
    action: Option<ProfilesAction>,
}

#[derive(clap::Subcommand, Debug)]
enum ProfilesAction {
    /// Make a profile, like staging.
    New { name: String },
    /// Rename a profile. Its keys stay in it; NAME_OLD keys become NAME_NEW when that's free.
    Rename { old: String, new: String },
    /// Delete a profile. Its keys stay, as keys of their own.
    #[command(visible_alias = "remove")]
    Delete { name: String },
    /// Make a key a profile's value of a name, like API_KEY_STAGING for API_KEY in staging.
    Put {
        /// The stored key, like API_KEY_STAGING.
        key: String,
        /// The profile, like staging.
        profile: String,
        /// The name it fills. Without it, the key's name without the profile's ending.
        #[arg(long)]
        fills: Option<String>,
    },
    /// Take a key out of its profile. It stays, as a key of its own.
    Take { key: String },
}

impl ProfilesCommand {
    pub fn changes_keys(&self) -> bool {
        self.action.is_some()
    }

    pub fn run(&self) -> Outcome {
        let context = Context::current();
        match &self.action {
            None => list(&context),
            Some(ProfilesAction::New { name }) => {
                let profile = Profile::new(name)?;
                context.vault.create_profile(&profile)?;
                terminal::say(&format!(
                    "Made the profile {profile}. Add a key to it with: keynook add NAME --profile {profile}"
                ));
                Ok(())
            }
            Some(ProfilesAction::Rename { old, new }) => {
                let (old, new) = (Profile::new(old)?, Profile::new(new)?);
                let renamed = rename(&context, &old, &new)?;
                terminal::say(&format!("Renamed the profile {old} to {new}."));
                for (was, now) in renamed {
                    terminal::dim(&format!("  {was} is now {now}"));
                }
                Ok(())
            }
            Some(ProfilesAction::Delete { name }) => {
                let profile = Profile::new(name)?;
                let released = delete(&context, &profile)?;
                terminal::say(&format!("Deleted the profile {profile}."));
                if !released.is_empty() {
                    let names: Vec<String> = released.iter().map(ToString::to_string).collect();
                    terminal::dim(&format!(
                        "Its keys stay, as keys of their own: {}",
                        names.join(", ")
                    ));
                }
                Ok(())
            }
            Some(ProfilesAction::Put {
                key,
                profile,
                fills,
            }) => {
                let key = key_name(key)?;
                let profile = Profile::new(profile)?;
                let fills = match fills {
                    Some(raw) => key_name(raw)?,
                    None => profile.base(&key).ok_or_else(|| {
                        Failure::from(KeynookError::with_hint(
                            format!(
                                "{key} doesn't end in {}, so say which name it fills.",
                                profile.suffix()
                            ),
                            format!("Like: keynook profiles put {key} {profile} --fills NAME"),
                        ))
                    })?,
                };
                context.vault.put_in_profile(&key, &fills, &profile)?;
                terminal::say(&format!("{key} is now the {profile} value of {fills}."));
                Ok(())
            }
            Some(ProfilesAction::Take { key }) => {
                let key = key_name(key)?;
                if context.vault.take_from_profile(&key)? {
                    terminal::say(&format!("{key} is a key of its own now, in no profile."));
                } else {
                    terminal::say(&format!("{key} isn't in a profile."));
                }
                Ok(())
            }
        }
    }
}

/// Every profile, the one on everywhere marked, with the names its keys fill.
fn list(context: &Context) -> Outcome {
    let book = context.vault.profile_book()?;
    let on = context.global_profile();
    let registered = context.vault.names()?;
    if book.profiles.is_empty() {
        println!("No profiles. Make one with: keynook profiles new NAME");
        return Ok(());
    }
    for profile in &book.profiles {
        let mark = if on.as_ref() == Some(profile) {
            out("  on everywhere", Style::Green)
        } else {
            String::new()
        };
        println!("{}{mark}", out(profile.name(), Style::Bold));
        let members: Vec<_> = book
            .members_of(profile)
            .filter(|m| registered.contains(&m.key))
            .collect();
        if members.is_empty() {
            println!(
                "{}",
                out(
                    &format!("  no keys yet: keynook add NAME --profile {profile}"),
                    Style::Dim
                )
            );
        }
        let width = members
            .iter()
            .map(|m| m.fills.as_str().len())
            .max()
            .unwrap_or(0);
        for member in members {
            println!(
                "  {}  ← {}",
                out(&format!("{:width$}", member.fills.as_str()), Style::Bold),
                member.key
            );
        }
    }
    Ok(())
}

/// Renames a profile, and the profile on everywhere with it. Returns the keys renamed.
pub fn rename(
    context: &Context,
    old: &Profile,
    new: &Profile,
) -> Result<Vec<(KeyName, KeyName)>, KeynookError> {
    let renamed = context.vault.rename_profile(old, new)?;
    if context.global_profile().as_ref() == Some(old) {
        set_global(context, Some(new))?;
    }
    Ok(renamed)
}

/// Deletes a profile, turning it off everywhere if it was on. Returns the keys it held.
pub fn delete(context: &Context, profile: &Profile) -> Result<Vec<KeyName>, KeynookError> {
    let released = context.vault.delete_profile(profile)?;
    if context.global_profile().as_ref() == Some(profile) {
        set_global(context, None)?;
    }
    Ok(released)
}

fn set_global(context: &Context, profile: Option<&Profile>) -> Result<(), KeynookError> {
    let store = context.preferences();
    let mut preferences = store.load();
    preferences.profile = profile.map(|p| p.name().to_owned());
    store.save(&preferences)?;
    context.vault.publish_all()?;
    Ok(())
}
