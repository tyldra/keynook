//! The full-screen view, wired to this program.

use keynook_core::project::Project;
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};

use crate::context::Context;
use crate::{Failure, Outcome, clipboard, terminal};

struct Host {
    context: Context,
    project: Option<Project>,
    /// What to do once the view has closed: these ask for a passphrase in the terminal.
    after: std::cell::Cell<Option<After>>,
}

#[derive(Clone, Copy)]
enum After {
    Backup,
    Uninstall,
}

impl keynook_tui::Host for Host {
    fn keynook(&self) -> &Keynook {
        &self.context.keynook
    }

    fn project(&self) -> Option<Project> {
        self.project.clone()
    }

    fn confirm_person(&self, what: &str) -> Result<(), KeynookError> {
        self.context.confirm_person(what)
    }

    fn copy(&self, value: &SecretValue, seconds: u64) -> Result<(), KeynookError> {
        clipboard::copy(&self.context.executable, value, seconds)
    }

    fn announcement(&self) -> Option<String> {
        crate::updates::announcement()
    }

    fn share(&self, name: &KeyName, on: bool) -> Result<String, KeynookError> {
        let applied = if on {
            crate::share::share(&self.context, name)?
        } else {
            crate::share::unshare(&self.context, name)?
        };
        if let Some(problem) = applied.problems.first() {
            return Err(KeynookError::new(problem.clone()));
        }
        Ok(if on {
            format!("Shared {name}; new terminals and apps get it")
        } else {
            format!("{name} is no longer shared")
        })
    }

    fn shared_changed(&self, gone: Option<&KeyName>) {
        let gone = gone.map(std::slice::from_ref).unwrap_or_default();
        crate::share::sync(&self.context, gone);
    }

    fn set_up_agents(&self) -> Result<String, KeynookError> {
        crate::lifecycle::set_up_agents(&self.context)
    }

    fn shells_changed(&self) {
        crate::share::sync_blocks(&self.context);
    }

    fn check_updates(&self) -> Result<String, KeynookError> {
        crate::lifecycle::check_for_update(&self.context)
    }

    fn uninstall(&self) -> Result<(), KeynookError> {
        self.after.set(Some(After::Uninstall));
        Ok(())
    }

    fn backup(&self) -> Result<(), KeynookError> {
        self.after.set(Some(After::Backup));
        Ok(())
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
        after: Default::default(),
    };
    keynook_tui::run(&host)
        .map_err(|error| Failure::from(KeynookError::new(format!("The view stopped: {error}"))))?;
    match host.after.take() {
        None => Ok(()),
        Some(After::Backup) => crate::backup::save(&host.context, None).map(|_| ()),
        Some(After::Uninstall) => {
            crate::lifecycle::backup_first(&host.context, false)?;
            finish_uninstall(&host.context)
        }
    }
}

fn finish_uninstall(context: &Context) -> Outcome {
    let (done, problems) = crate::lifecycle::uninstall(context);
    {
        for line in &done {
            println!("{line}");
        }
        for problem in &problems {
            terminal::warn(problem);
        }
        if !problems.is_empty() {
            return Err(Failure::Exit(1));
        }
        println!("Keynook is uninstalled.");
    }
    Ok(())
}
