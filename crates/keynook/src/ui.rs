//! The full-screen view, wired to this program.

use keynook_core::project::Project;
use keynook_core::{Keynook, KeynookError, SecretValue};

use crate::context::Context;
use crate::{Failure, Outcome, clipboard, terminal};

struct Host {
    context: Context,
    project: Option<Project>,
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

    fn set_up_agents(&self) -> Result<String, KeynookError> {
        crate::lifecycle::set_up_agents(&self.context)
    }
}

pub fn run() -> Outcome {
    let context = Context::current();
    if !terminal::stdin_is_terminal() || !terminal::is_terminal(terminal::Stream::Out) {
        // In a pipe or a script, plain keynook lists the keys instead.
        return crate::keys::list_names(&context);
    }
    let project = context.project_here().ok();
    let host = Host { context, project };
    keynook_tui::run(&host)
        .map_err(|error| Failure::from(KeynookError::new(format!("The view stopped: {error}"))))
}
