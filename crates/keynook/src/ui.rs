use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::rc::Rc;

use keynook_core::KeynookError;
use keynook_core::plain_text_scan::PlainTextScan;
use keynook_core::platform::AgentStatus;
use keynook_core::preferences::PreferenceStore;
use keynook_core::project::{Profile, Project, TrustStatus};
use keynook_core::updates::{Release, UpdateStore, is_newer};
use keynook_tui::profiles_page::{ProfileEdit, deleted_words, edit_with_vault, renamed_words};
use keynook_tui::{
    FoundKeys, ProfileReach, ProfileView, ScreenServices, SettingsAccess, SettingsChange,
    SettingsState, UiExit,
};
use time::OffsetDateTime;

use crate::context::{Context, VERSION};
use crate::profile::{ActiveProfile, ProfileSource, current_directory, require_project};
use crate::profiles_cmd;
use crate::{Outcome, clipboard, hardening, installers, keys, lifecycle, setup, terminal, updates};

/// Open the full-screen key manager. Plain keynook opens it too.
///
/// Move with the arrow keys, press enter to copy a value, and ? for every key. Values never appear
/// on the screen until you press tab.
#[derive(clap::Args, Debug, Default)]
pub struct Ui {}

impl Ui {
    pub fn run(&self) -> Outcome {
        // Plain keynook in a script, or with its output piped, keeps getting the list.
        if !keynook_tui::is_available() {
            return keys::List::default().run();
        }
        let context = Rc::new(Context::current());
        let services = services(&context);
        updates::check_in_background(&context);
        // The first time, offer to connect terminals and apps, unless something already is.
        let preferences = context.preferences().load();
        let connected = lifecycle::shells(&context, false)
            .iter()
            .any(|s| s.is_installed())
            || context.platform.login_item.status() != AgentStatus::NotInstalled;
        let offer_setup = !preferences.setup_offered && !connected;
        // A newer version opens its own dialog once; after that the header mentions it.
        let state = UpdateStore::new(&context.environment.config_directory).load();
        let newer = state
            .latest
            .clone()
            .filter(|latest| is_newer(latest, VERSION));
        let offer_update = if offer_setup || state.offered == newer {
            None
        } else {
            newer
        };
        let announcement = if offer_update.is_none() {
            updates::announcement()
        } else {
            None
        };
        let exit = keynook_tui::run(
            services,
            announcement.as_deref(),
            offer_setup,
            offer_update.as_deref(),
        )
        .map_err(|error| {
            KeynookError::new(format!("Couldn't open the full-screen view: {error}"))
        })?;
        match exit {
            UiExit::Quit => Ok(()),
            UiExit::Uninstall => {
                lifecycle::report(lifecycle::uninstall(&context));
                // Ends here, so no update check writes Keynook's files back.
                std::process::exit(0);
            }
            UiExit::Update(_) => {
                lifecycle::require_real(&context, "the program")?;
                let release = updates::latest()?;
                // Scoop and winget install once this keynook ends, so there is nothing to open yet.
                if updates::install_release(&release, &context.executable, false)?
                    != Some(installers::Done::Now)
                {
                    return Ok(());
                }
                terminal::say(&format!("Opening Keynook {}…", release.version));
                reopen(&context.executable);
                terminal::say("Updated. Run keynook to open the new version.");
                Ok(())
            }
        }
    }
}

/// Starts the new version in this terminal: in place of this process where the system allows it.
fn reopen(executable: &str) {
    hardening::restore();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Only returns when it fails.
        let _ = std::process::Command::new(executable).exec();
    }
    #[cfg(windows)]
    {
        if let Ok(status) = std::process::Command::new(executable).status() {
            std::process::exit(status.code().unwrap_or(0));
        }
    }
    hardening::apply();
}

fn services(context: &Rc<Context>) -> ScreenServices {
    let copy_context = context.clone();
    let checks_context = context.clone();
    let mut services = ScreenServices::new(
        context.vault.clone(),
        move |_, value| {
            let seconds = copy_context.preferences().load().clipboard_seconds;
            clipboard::copy(&copy_context.executable, value, u64::from(seconds))
        },
        move || setup::checks(&checks_context),
        |path| {
            let expanded = keys::expand_tilde(path);
            std::fs::read_to_string(&expanded)
                .map_err(|error| KeynookError::new(format!("Couldn't read {path}: {error}")))
        },
    );
    services.store_name = context.platform.store_name.to_owned();
    services.settings = Some(settings_access(context.clone()));
    let export_context = context.clone();
    services.export = Some(Box::new(move |path| {
        lifecycle::export(&export_context, path, None, false)
    }));
    let scan_context = context.clone();
    services.plain_text_keys = Box::new(move || plain_text_keys(&scan_context));
    let view_context = context.clone();
    services.profile = Box::new(move || profile_view(&view_context));
    let switch_context = context.clone();
    services.switch_profile = Some(Box::new(move |profile, reach| {
        switch_profile(&switch_context, profile, reach)
    }));
    services.import_suggestions = Box::new(import_suggestions);
    let edit_context = context.clone();
    services.edit_profiles = Box::new(move |edit| edit_profiles(&edit_context, edit));
    services
}

/// A change made on the Profiles page. Renaming or deleting the profile that's on everywhere
/// changes Settings too, as keynook profiles does.
fn edit_profiles(context: &Context, edit: ProfileEdit) -> Result<String, KeynookError> {
    let message = match edit {
        ProfileEdit::Rename(old, new) => {
            let renamed = profiles_cmd::rename(context, &old, &new)?;
            renamed_words(&old, &new, renamed.len())
        }
        ProfileEdit::Delete(profile) => {
            let released = profiles_cmd::delete(context, &profile)?;
            deleted_words(&profile, released.len())
        }
        other => edit_with_vault(&context.vault, other)?,
    };
    context.keys_changed();
    Ok(message)
}

/// The profile on where the screen opened, and the project there once it's allowed.
fn profile_view(context: &Context) -> ProfileView {
    let Ok(active) = ActiveProfile::current(context, None, true, false, true) else {
        return ProfileView::default();
    };
    let mut uses = BTreeSet::new();
    if let Some(file) = &active.file {
        uses.extend(file.names.iter().cloned());
        for line in file.lines.values().flatten() {
            uses.insert(line.variable.clone());
            if let Some(key) = &line.key {
                uses.insert(key.clone());
            }
        }
    }
    let allowed = matches!(active.status, Some(TrustStatus::Allowed(_)));
    let source = active.source.and_then(|source| match source {
        ProfileSource::Chosen => None,
        ProfileSource::Terminal => Some(keynook_tui::ProfileSource::Terminal),
        ProfileSource::Folder => Some(keynook_tui::ProfileSource::Folder),
        ProfileSource::Everywhere => Some(keynook_tui::ProfileSource::Everywhere),
        ProfileSource::FileDefault => Some(keynook_tui::ProfileSource::FileDefault),
    });
    let project = if allowed {
        active
            .project
            .as_ref()
            .and_then(|p| p.directory().file_name())
            .map(|name| name.to_string_lossy().into_owned())
    } else {
        None
    };
    ProfileView {
        profile: active.profile,
        source,
        project,
        profiles: active.file.map(|f| f.profiles).unwrap_or_default(),
        uses,
    }
}

/// The profile dialog's switch: the same as keynook profile NAME in the project's folder, or
/// keynook profile NAME --global. Returns what to tell the person.
fn switch_profile(
    context: &Context,
    profile: Option<Profile>,
    reach: ProfileReach,
) -> Result<String, KeynookError> {
    match reach {
        ProfileReach::Folder => {
            let project = require_project()?;
            let trust = context.trust();
            if !matches!(trust.status(&project), TrustStatus::Allowed(_)) {
                return Err(KeynookError::with_hint(
                    format!("{} isn't allowed.", context.display(&project.file)),
                    "Read it, then run: keynook allow",
                ));
            }
            let file = project.parsed()?;
            if let Some(profile) = &profile
                && !file.profiles.is_empty()
                && !file.profiles.contains(profile)
            {
                let names: Vec<&str> = file.profiles.iter().map(Profile::name).collect();
                return Err(KeynookError::new(format!(
                    "This project has no profile {profile}; it has {}.",
                    names.join(", ")
                )));
            }
            trust.choose(profile.as_ref(), &project)?;
            context.keys_changed();
            let shown = profile.unwrap_or_else(|| file.default_profile());
            Ok(format!(
                "Profile {shown} is on in this folder. Its terminals switch at their next command."
            ))
        }
        ProfileReach::Everywhere => {
            let store = context.preferences();
            let mut preferences = store.load();
            preferences.profile = profile.as_ref().map(|p| p.name().to_owned());
            store.save(&preferences)?;
            context.vault.publish_all()?;
            context.keys_changed();
            let apps = context.vault.gives_apps_keys();
            let mut message = match (&profile, apps) {
                (Some(profile), true) => format!(
                    "Profile {profile} is on everywhere. Reopen apps to give them its values."
                ),
                (Some(profile), false) => format!("Profile {profile} is on everywhere."),
                (None, true) => {
                    "No profile is on everywhere now. Reopen apps to give them the plain keys."
                        .into()
                }
                (None, false) => "No profile is on everywhere now.".into(),
            };
            if let Some(project) = Project::find(&current_directory())
                && let Some(saved) = context.trust().chosen(&project)
            {
                message.push_str(&format!(" This folder keeps its own profile, {saved}."));
            }
            Ok(message)
        }
    }
}

/// Files import could read whose names start with what's typed: in the typed folder, or here.
/// Names only; nothing is read.
fn import_suggestions(typed: &str) -> Vec<String> {
    let slash = typed.rfind(['/', std::path::MAIN_SEPARATOR]);
    let folder_text = slash.map_or("", |i| &typed[..=i]);
    let prefix = slash.map_or(typed, |i| &typed[i + 1..]);
    let folder = if folder_text.is_empty() {
        current_directory()
    } else {
        keys::expand_tilde(folder_text)
    };
    let startup = [
        ".zshrc",
        ".zprofile",
        ".bashrc",
        ".bash_profile",
        ".profile",
    ];
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            let lower = name.to_lowercase();
            let importable = lower.starts_with(".env")
                || lower.ends_with(".env")
                || lower.ends_with(".json")
                || lower.ends_with(".csv")
                || lower.ends_with(".ps1")
                || startup.contains(&lower.as_str());
            importable && name.starts_with(prefix) && name != prefix
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .take(8)
        .map(|name| format!("{folder_text}{name}"))
        .collect()
}

/// Startup files that set keys in plain text, counted by file; names only, never values.
fn plain_text_keys(context: &Context) -> Vec<FoundKeys> {
    let zdotdir = std::env::var("ZDOTDIR").ok();
    let scan = PlainTextScan {
        files: PlainTextScan::startup_files(&context.environment.home, zdotdir.as_deref()),
    };
    let registered: HashSet<_> = context
        .vault
        .names()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut by_file: std::collections::BTreeMap<std::path::PathBuf, HashSet<String>> =
        Default::default();
    for finding in scan.findings(&registered) {
        by_file
            .entry(finding.file)
            .or_default()
            .insert(finding.name);
    }
    let shell = lifecycle::shell(context);
    by_file
        .into_iter()
        .map(|(file, names)| FoundKeys {
            file: shell.display(&file),
            path: file.to_string_lossy().into_owned(),
            count: names.len(),
        })
        .collect()
}

/// Settings in the screen: the login item, automatic updates and the clipboard timer, each
/// stored where the matching command keeps it.
fn settings_access(context: Rc<Context>) -> SettingsAccess {
    let directory = context.environment.config_directory.clone();
    let load_context = context.clone();
    let load_directory = directory.clone();
    let load = move || {
        let context = &load_context;
        let updates = UpdateStore::new(&load_directory).load();
        let preferences = PreferenceStore::new(&load_directory).load();
        let newer = updates
            .latest
            .clone()
            .filter(|latest| is_newer(latest, VERSION));
        let installed = context.platform.login_item.status() != AgentStatus::NotInstalled;
        let shell = lifecycle::shell(context);
        let preview = context.environment.is_preview();
        SettingsState {
            terminals: !preview && shell.is_installed(),
            shell_file: shell.display(&shell.file),
            open_at_login: !preview && installed,
            automatic_updates: updates.automatic,
            clipboard_seconds: preferences.clipboard_seconds,
            shell_ready: std::env::var_os("KEYNOOK_SHELL").is_some(),
            version: VERSION.into(),
            newer_version: newer,
            key_count: context.vault.names().map(|n| n.len()).unwrap_or(0),
            accent: preferences.accent,
            profile: preferences.profile,
            profiles: context
                .vault
                .profile_book()
                .map(|book| book.profiles.iter().map(|p| p.name().to_owned()).collect())
                .unwrap_or_default(),
            gives_apps: context.vault.gives_apps_keys(),
        }
    };
    let apply_context = context.clone();
    let apply_directory = directory.clone();
    let apply = move |change: SettingsChange| -> Result<(), KeynookError> {
        let context = &apply_context;
        let updates = UpdateStore::new(&apply_directory);
        let preferences = PreferenceStore::new(&apply_directory);
        match change {
            SettingsChange::Terminals(on) => lifecycle::set_terminals(on, context)?,
            SettingsChange::SetupOffered => {
                let mut saved = preferences.load();
                saved.setup_offered = true;
                preferences.save(&saved)?;
            }
            SettingsChange::UpdateOffered(version) => {
                let mut state = updates.load();
                state.offered = Some(version);
                updates.save(&state)?;
            }
            SettingsChange::OpenAtLogin(on) => {
                lifecycle::require_real(context, "the login item")?;
                if on {
                    context.platform.login_item.install(&context.executable)?;
                } else {
                    context.platform.login_item.uninstall()?;
                }
            }
            SettingsChange::AutomaticUpdates(on) => {
                let mut state = updates.load();
                state.automatic = on;
                state.automatic_chosen = true;
                updates.save(&state)?;
            }
            SettingsChange::ClipboardSeconds(seconds) => {
                let mut saved = preferences.load();
                saved.clipboard_seconds = seconds;
                preferences.save(&saved)?;
            }
            SettingsChange::Accent(accent) => {
                let mut saved = preferences.load();
                saved.accent = accent;
                preferences.save(&saved)?;
            }
            SettingsChange::Profile(profile) => {
                let mut saved = preferences.load();
                saved.profile = profile
                    .map(|p| Profile::new(&p).map(|p| p.name().to_owned()))
                    .transpose()?;
                preferences.save(&saved)?;
                context.vault.publish_all()?;
                context.keys_changed();
            }
        }
        Ok(())
    };
    let check = move || -> Result<Option<String>, KeynookError> {
        let release: Release = updates::latest()?;
        let store = UpdateStore::new(Path::new(&directory));
        let mut state = store.load();
        state.checked = Some(OffsetDateTime::now_utc());
        state.latest = Some(release.version.clone());
        let _ = store.save(&state);
        Ok(is_newer(&release.version, VERSION).then_some(release.version))
    };
    SettingsAccess {
        load: Box::new(load),
        apply: Box::new(apply),
        check_for_update: Some(Box::new(check)),
    }
}
