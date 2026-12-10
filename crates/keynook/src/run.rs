//! `keynook run`: one command with the project's keys, its output masked.

use std::io::{Read, Write};
use std::process::{Command, ExitStatus, Stdio};

use keynook_core::mask::Masker;
use keynook_core::needs::{Need, Source};
use keynook_core::{Access, KeyName, KeynookError, NeedState, SecretValue};
use time::OffsetDateTime;

use crate::context::{Context, key_name};
use crate::terminal;
use crate::{Failure, Outcome, hardening};

/// The exit status for "no access": BSD's EX_NOPERM, so scripts and agents can tell it from
/// the command's own failure.
pub const NO_ACCESS: i32 = 77;

/// Run a command with the keys the project here reads.
///
/// The names come from the project's own files (.env.example, .env and the like), plus any
/// added with keynook need. The first run asks you to approve, with Touch ID, Windows Hello
/// or your device password; the approval lasts a while (keynook settings). Values the
/// command prints show as <NAME>.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Run {
    /// Also pass this key, by its name. Repeat for more.
    #[arg(long = "key", short = 'k', value_name = "NAME")]
    keys: Vec<String>,
    /// Show the command's output as it is, values included.
    #[arg(long)]
    no_mask: bool,
    /// Use this profile of the project (dev, qa, prod...) instead of its default one.
    #[arg(long, alias = "env", value_name = "PROFILE")]
    profile: Option<String>,
    /// The command and its arguments.
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

impl Run {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let project = context.project_here()?;
        let environment = crate::context::env_name(self.profile.as_ref())?;
        let mut plan = context.keynook.plan_in(&project, environment.as_ref())?;
        // Listing the store costs a moment; only -k needs it.
        let stored = if self.keys.is_empty() {
            Vec::new()
        } else {
            context.keynook.keys()?
        };
        for raw in &self.keys {
            let name = key_name(raw)?;
            if !stored.contains(&name) {
                return Err(missing(&name, context.keynook.store_name).into());
            }
            if !plan.needs.iter().any(|n| n.need.name == name) {
                plan.needs.push(NeedState {
                    need: Need {
                        key: name.clone(),
                        name,
                        source: Source::Added,
                    },
                    present: true,
                    in_environment: false,
                    in_other_profile: false,
                });
            }
        }
        for state in plan.missing() {
            let place = match &plan.environment {
                Some(environment) if state.in_other_profile => {
                    format!("{} has no value in {environment}", state.need.name)
                }
                _ => format!(
                    "{} isn't in the {}",
                    state.need.key, context.keynook.store_name
                ),
            };
            terminal::dim(&format!(
                "keynook: {place}; add it with: {}",
                plan.add_command(state)
            ));
        }
        let shown = self.command.join(" ");
        match context
            .keynook
            .access(&plan, Some(&shown), OffsetDateTime::now_utc())
        {
            Access::Granted(_) => {}
            Access::Denied => {
                terminal::say("keynook: not approved; the command didn't run.");
                return Err(Failure::Exit(NO_ACCESS));
            }
            Access::Unavailable(reason) => {
                terminal::say(&format!("keynook: couldn't ask for approval: {reason}."));
                terminal::say("Approve this project for a while in a terminal: keynook allow");
                return Err(Failure::Exit(NO_ACCESS));
            }
        }
        let values = context.keynook.values(&plan)?;
        if self.no_mask {
            // Unmasked output shows values: only a person at a terminal, after approving.
            if !(terminal::stdin_is_terminal() && terminal::is_terminal(terminal::Stream::Out)) {
                return Err(KeynookError::with_hint(
                    "--no-mask works only for a person at a terminal.",
                    "Run it in your own terminal, or leave the output masked.",
                )
                .into());
            }
            context.confirm_person("show values in this command's output")?;
        }
        let mask = !self.no_mask && context.keynook.settings().mask;
        let status = start(&self.command, &values, mask)?;
        match code(status) {
            0 => Ok(()),
            code => Err(Failure::Exit(code)),
        }
    }
}

fn missing(name: &KeyName, store: &str) -> KeynookError {
    KeynookError::with_hint(
        format!("There's no {name} in the {store}."),
        format!("Add it with: keynook add {name}"),
    )
}

/// The shell's way of reporting a status: the code, or 128 plus the signal.
pub fn code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    1
}

/// Starts the command with `values` in its environment and waits for it.
pub fn start(
    command: &[String],
    values: &[(KeyName, SecretValue)],
    mask: bool,
) -> Result<ExitStatus, KeynookError> {
    let masker = Masker::new(values.iter().map(|(n, v)| (n.as_str(), v.exposed())));
    let mut child = Command::new(&command[0]);
    child.args(&command[1..]);
    for (name, value) in values {
        child.env(name.as_str(), value.exposed());
    }
    hardening::restore();
    let failed = |error: std::io::Error| {
        KeynookError::new(format!("Couldn't start {}: {error}", command[0]))
    };
    if !mask || masker.is_empty() {
        return child.status().map_err(failed);
    }
    let _guard = signals::ignore_interrupts();
    #[cfg(unix)]
    if terminal::is_terminal(terminal::Stream::Out) {
        return pty::run(child, masker).map_err(failed);
    }
    piped(child, masker).map_err(failed)
}

/// Output through pipes: standard output and error each masked on their own.
fn piped(mut command: Command, masker: Masker) -> std::io::Result<ExitStatus> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let secrets = masker;
    let out = child.stdout.take().expect("piped stdout");
    let err = child.stderr.take().expect("piped stderr");
    let mut err_masker = secrets.clone_empty();
    let mut out_masker = secrets;
    let err_thread = std::thread::spawn(move || copy(err, std::io::stderr(), &mut err_masker));
    copy(out, std::io::stdout(), &mut out_masker);
    let _ = err_thread.join();
    child.wait()
}

/// Copies `from` to `to` through `masker` until the end, or until `to` is gone.
fn copy(mut from: impl Read, mut to: impl Write, masker: &mut Masker) {
    let mut buffer = [0u8; 8192];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if to
                    .write_all(&masker.push(&buffer[..read]))
                    .and_then(|()| to.flush())
                    .is_err()
                {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            // A pseudo-terminal reports the end, once the command closes it, as an error.
            Err(_) => break,
        }
    }
    let _ = to.write_all(&masker.finish());
    let _ = to.flush();
}

/// While Keynook passes output on, Ctrl-C and Ctrl-\ go to the command (they reach the whole
/// foreground group) and Keynook waits for it to end rather than ending first.
#[cfg(unix)]
#[allow(unsafe_code)]
mod signals {
    extern "C" fn nothing(_: libc::c_int) {}

    pub struct Guard;

    pub fn ignore_interrupts() -> Guard {
        // SAFETY: `nothing` is a valid handler that touches no state. A caught signal goes
        // back to its default in the command when it starts, unlike an ignored one.
        unsafe {
            libc::signal(libc::SIGINT, nothing as *const () as libc::sighandler_t);
            libc::signal(libc::SIGQUIT, nothing as *const () as libc::sighandler_t);
        }
        Guard
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            // SAFETY: SIG_DFL is always a valid disposition.
            unsafe {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGQUIT, libc::SIG_DFL);
            }
        }
    }
}

#[cfg(not(unix))]
mod signals {
    pub struct Guard;
    pub fn ignore_interrupts() -> Guard {
        Guard
    }
}

/// In a terminal, the command writes to a pseudo-terminal, so it keeps its colours and
/// progress bars, and Keynook masks what comes out of it.
#[cfg(unix)]
#[allow(unsafe_code)]
mod pty {
    use std::fs::File;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::process::{Command, ExitStatus, Stdio};

    use keynook_core::mask::Masker;

    pub fn run(mut command: Command, mut masker: Masker) -> std::io::Result<ExitStatus> {
        let mut size: libc::winsize = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: TIOCGWINSZ writes a winsize into the struct passed for the call.
        unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
        let mut primary: libc::c_int = -1;
        let mut secondary: libc::c_int = -1;
        // SAFETY: openpty writes two descriptors into the integers passed; the name buffer is
        // null (not wanted), and the settings and size are read only.
        let opened = unsafe {
            libc::openpty(
                &mut primary,
                &mut secondary,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                // Raw, as the size is *mut on macOS and *const on Linux.
                &raw mut size,
            )
        };
        if opened != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: openpty just returned these descriptors, and nothing else owns them.
        let (primary, secondary) = unsafe {
            (
                OwnedFd::from_raw_fd(primary),
                OwnedFd::from_raw_fd(secondary),
            )
        };
        let err = secondary.try_clone()?;
        let mut child = command
            .stdout(Stdio::from(secondary))
            .stderr(Stdio::from(err))
            .spawn()?;
        // The command holds the only copies of the secondary side now, so reading ends when
        // it, and anything it started, close it.
        drop(command);
        let reader = File::from(primary);
        super::copy(reader, std::io::stdout(), &mut masker);
        child.wait()
    }
}
