//! The full-screen view, wired to this program.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use keynook_core::project::Project;
use keynook_core::updates::{Installation, UpdateState, UpdateStore};
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};
use keynook_tui::{Automatic, Found, Offer};
use time::OffsetDateTime;

use crate::context::{Context, VERSION};
use crate::installers::Done;
use crate::{Failure, Outcome, clipboard, terminal, updates};

/// While the view is open it asks for a check this often at most: offline, one stays due.
const BETWEEN_CHECKS: Duration = Duration::from_secs(10 * 60);

struct Host {
    context: Context,
    project: Option<Project>,
    /// When the view last started a check for a newer version.
    checked: std::cell::Cell<Option<Instant>>,
    /// What to do once the view has closed: these may ask for a password in the terminal.
    after: std::cell::Cell<Option<After>>,
}

#[derive(Clone, Copy)]
enum After {
    Uninstall,
    Update,
}

impl Host {
    fn update_store(&self) -> UpdateStore {
        UpdateStore::new(&self.context.environment.config_directory)
    }

    fn offer_of(
        &self,
        version: String,
        about: Option<String>,
        installation: &Installation,
    ) -> Offer {
        let can_update = !matches!(installation, Installation::Pacman | Installation::Other(_));
        let note = match installation {
            Installation::Script(_) | Installation::Manual(_) => {
                "Keynook installs it and opens again.".to_owned()
            }
            Installation::Scoop { .. } => {
                "Scoop installs it once Keynook has closed. Open Keynook again after that."
                    .to_owned()
            }
            Installation::Homebrew { .. } => {
                "Homebrew installs it, then Keynook opens again.".to_owned()
            }
            Installation::Pacman | Installation::Other(_) => installation.how_to_update(),
            managed => format!(
                "{} installs it and may ask for your password, then Keynook opens again.",
                managed.manager().unwrap_or("Your package manager")
            ),
        };
        Offer {
            version,
            current: VERSION.to_owned(),
            about,
            note: Some(note),
            can_update,
        }
    }
}

impl keynook_tui::Host for Host {
    fn keynook(&self) -> &Keynook {
        &self.context.keynook
    }

    fn project(&self) -> Option<Project> {
        self.project.clone()
    }

    fn copy(&self, value: &SecretValue, seconds: u64) -> Result<(), KeynookError> {
        clipboard::copy(&self.context.executable, value, seconds)
    }

    fn announcement(&self) -> Option<String> {
        updates::announcement()
    }

    fn offer(&self) -> Option<Offer> {
        if updates::is_disabled() {
            return None;
        }
        if self
            .checked
            .get()
            .is_none_or(|checked| checked.elapsed() >= BETWEEN_CHECKS)
        {
            self.checked.set(Some(Instant::now()));
            updates::check_in_background(&self.context);
        }
        let state: UpdateState = self.update_store().load();
        let version = updates::announced(&self.context, &state)?;
        let installation = updates::installation(&self.context);
        let updates_itself = installation.no_automatic_updates().is_none();
        state
            .may_offer(&version, VERSION, updates_itself, OffsetDateTime::now_utc())
            .then(|| self.offer_of(version, state.about, &installation))
    }

    fn update(&self) -> Result<(), KeynookError> {
        self.after.set(Some(After::Update));
        Ok(())
    }

    fn put_off(&self, version: &str, skip: bool) -> Result<(), KeynookError> {
        let store = self.update_store();
        let mut state = store.load();
        if skip {
            state.skipped = Some(version.to_owned());
        } else {
            state.offered = Some(version.to_owned());
            state.postponed = Some(OffsetDateTime::now_utc());
        }
        store.save(&state)
    }

    fn whats_new(&self, version: &str) -> Result<(), KeynookError> {
        let page = format!("https://github.com/tyldra/keynook/releases/tag/v{version}");
        let (program, arguments): (&str, &[&str]) = if cfg!(target_os = "macos") {
            ("open", &[])
        } else if cfg!(windows) {
            ("rundll32", &["url.dll,FileProtocolHandler"])
        } else {
            ("xdg-open", &[])
        };
        let opened = Command::new(program)
            .args(arguments)
            .arg(&page)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match opened {
            Ok(_) => Ok(()),
            Err(_) => Err(KeynookError::new(format!("Open {page}"))),
        }
    }

    fn automatic_updates(&self) -> Automatic {
        if updates::is_disabled() {
            return Automatic::Unavailable {
                value: "checks are off".into(),
                reason: "KEYNOOK_NO_UPDATE_CHECK turns looking for new versions off.".into(),
            };
        }
        let installation = updates::installation(&self.context);
        match installation.no_automatic_updates() {
            None => Automatic::Switch(self.update_store().load().automatic),
            Some(reason) => Automatic::Unavailable {
                value: installation
                    .manager()
                    .map_or_else(|| "not for this copy".into(), |name| format!("with {name}")),
                reason,
            },
        }
    }

    fn set_automatic_updates(&self, on: bool) -> Result<String, KeynookError> {
        crate::lifecycle::set_automatic_updates(&self.context, on)
    }

    fn share(&self, name: &KeyName, on: bool) -> Result<String, KeynookError> {
        let applied = if on {
            crate::share::share(&self.context, name)?
        } else {
            crate::share::unshare(&self.context, std::slice::from_ref(name))?
        };
        first_problem(applied)?;
        Ok(if on {
            format!("Shared {name}; new terminals and apps get it")
        } else {
            format!("{name} is no longer shared")
        })
    }

    fn shared_changed(&self, gone: Option<&KeyName>) -> Result<(), KeynookError> {
        let gone = gone.map(std::slice::from_ref).unwrap_or_default();
        first_problem(crate::share::sync(&self.context, gone))
    }

    fn set_up_agents(&self) -> Result<String, KeynookError> {
        crate::lifecycle::set_up_agents(&self.context)
    }

    fn shells_changed(&self) -> Result<(), KeynookError> {
        first_problem(crate::share::sync_blocks(&self.context))
    }

    fn check_updates(&self) -> Result<Found, KeynookError> {
        Ok(match crate::lifecycle::check_for_update(&self.context)? {
            None => Found::Nothing(format!("Keynook {VERSION} is the newest version")),
            Some(release) => Found::Newer(self.offer_of(
                release.version,
                release.about,
                &updates::installation(&self.context),
            )),
        })
    }

    fn uninstall(&self) -> Result<(), KeynookError> {
        self.after.set(Some(After::Uninstall));
        Ok(())
    }

    fn backup(&self, passphrase: &SecretValue) -> Result<String, KeynookError> {
        crate::backup::save_from_view(&self.context, passphrase)
    }
}

/// The view has one line to say what failed in.
fn first_problem(applied: keynook_core::shared::Applied) -> Result<(), KeynookError> {
    match applied.problems.into_iter().next() {
        Some(problem) => Err(KeynookError::new(problem)),
        None => Ok(()),
    }
}

pub fn run() -> Outcome {
    let context = Context::current();
    if !terminal::stdin_is_terminal() || !terminal::is_terminal(terminal::Stream::Out) {
        // In a pipe or a script, plain keynook lists the keys instead.
        return crate::keys::list_names(&context);
    }
    let project = context.project_here().ok();
    let host = Host {
        context,
        project,
        checked: Default::default(),
        after: Default::default(),
    };
    keynook_tui::run(&host)
        .map_err(|error| Failure::from(KeynookError::new(format!("The view stopped: {error}"))))?;
    match host.after.take() {
        None => Ok(()),
        Some(After::Uninstall) => {
            crate::lifecycle::backup_first(&host.context, false)?;
            finish_uninstall(&host.context)
        }
        Some(After::Update) => update_and_reopen(&host.context),
    }
}

/// Updates in the terminal, where a package manager can ask for a password, then puts the new
/// Keynook in this one's place.
fn update_and_reopen(context: &Context) -> Outcome {
    let release = updates::latest()?;
    if updates::install_release(&release, context)? == Done::WhenKeynookEnds {
        return Ok(());
    }
    let Some(program) = updates::updated_program(context) else {
        return Ok(());
    };
    let mut again = Command::new(&program);
    #[cfg(unix)]
    let error = std::os::unix::process::CommandExt::exec(&mut again);
    #[cfg(not(unix))]
    let error = match again.status() {
        Ok(status) if status.success() => return Ok(()),
        Ok(status) => return Err(Failure::Exit(status.code().unwrap_or(1))),
        Err(error) => error,
    };
    Err(KeynookError::with_hint(
        format!("Keynook is updated, but didn't open again: {error}"),
        "Run: keynook",
    )
    .into())
}

fn finish_uninstall(context: &Context) -> Outcome {
    let (done, problems) = crate::lifecycle::uninstall(context);
    for line in &done {
        outln!("{line}");
    }
    for problem in &problems {
        terminal::warn(problem);
    }
    if !problems.is_empty() {
        return Err(Failure::Exit(1));
    }
    outln!("Keynook is uninstalled.");
    Ok(())
}
