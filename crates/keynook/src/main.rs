//! keynook: keeps API keys in your system's secret store and shares them by name with your
//! terminals, apps, MCP servers and coding agents.

/// A line of data on stdout, as println! prints it, but one that a closed pipe doesn't end in a
/// panic: see `terminal::print`.
macro_rules! outln {
    () => {
        $crate::terminal::print("\n")
    };
    ($($argument:tt)*) => {
        $crate::terminal::print(&(format!($($argument)*) + "\n"))
    };
}

mod backup;
mod clipboard;
mod context;
mod envfile;
mod export;
mod hardening;
mod input;
mod installers;
mod keys;
mod lifecycle;
mod profiles;
mod projects;
mod run;
mod scan;
mod serve;
mod settings;
mod share;
mod terminal;
mod ui;
mod updates;

use clap::{CommandFactory, Parser, Subcommand};
use keynook_core::KeynookError;

use crate::context::{Context, VERSION};

/// Why a command stopped early.
#[derive(Debug)]
pub enum Failure {
    /// Explained to the person, with the step that fixes it.
    Error(KeynookError),
    /// The command line asked for something that can't be done.
    Usage(String),
    /// Already explained; exit with this status.
    Exit(i32),
}

impl Failure {
    pub fn usage(message: impl Into<String>) -> Self {
        Self::Usage(message.into())
    }
}

impl From<KeynookError> for Failure {
    fn from(error: KeynookError) -> Self {
        Self::Error(error)
    }
}

pub type Outcome = Result<(), Failure>;

macro_rules! groups {
    () => {
        "\x1b[1mUse\x1b[0m
  run        Run a command with the keys the project here reads
  status     What the project here reads, and what's missing
  profile    Choose the project's profile: dev, qa, prod...
  shell      Load the project's keys in shells inside it
  env-file   Serve the project's .env without writing it to disk

\x1b[1mKeys\x1b[0m
  add        Store a new key
  set        Replace a key's value
  rename     Rename a key, keeping its value
  remove     Delete a key
  list       Show your keys
  copy       Copy a value to the clipboard (terminal only)
  get        Print a value (terminal only)
  share      Give keys to every terminal and app
  unshare    Stop giving keys to every terminal and app
  export     Write keys or profiles out as .env files

\x1b[1mProjects\x1b[0m
  need       Add or take out a name the project here reads
  use        Fill a name here from another key

\x1b[1mKeynook\x1b[0m
  scan       Move keys written in plain text into the store
  backup     Save every key in one encrypted file
  restore    Put back the keys from a backup
  settings   Masking and the clipboard
  setup      Teach the coding agents here to use Keynook
  doctor     Check everything
  update     Install the newest version
  news       News from the maintainers
  uninstall  Remove Keynook and everything it added"
    };
}

/// Keeps API keys in your system's secret store and shares them by name with your terminals,
/// apps, MCP servers and coding agents.
///
/// Run keynook on its own for the full-screen view.
#[derive(Parser, Debug)]
#[command(
    name = "keynook",
    disable_version_flag = true,
    disable_help_subcommand = true,
    help_template = concat!(
        "{about-with-newline}\n{usage-heading} {usage}\n\n",
        groups!(),
        "\n\n\x1b[1mOptions\x1b[0m\n{options}"
    ),
)]
struct Cli {
    /// Print the version.
    #[arg(short = 'V', long)]
    version: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    Run(run::Run),
    Status(projects::Status),
    Profile(profiles::Profile),
    Shell(projects::ShellCommand),
    #[command(name = "env-file")]
    EnvFile(envfile::EnvFile),
    Add(keys::Add),
    #[command(visible_alias = "edit")]
    Set(keys::Set),
    Rename(keys::Rename),
    #[command(visible_aliases = ["rm", "delete"])]
    Remove(keys::Remove),
    #[command(visible_alias = "ls")]
    List(keys::List),
    Copy(keys::Copy),
    Get(keys::Get),
    Need(projects::NeedCommand),
    Use(projects::Use),
    Share(share::Share),
    Unshare(share::Unshare),
    Export(export::Export),
    Scan(scan::Scan),
    Backup(backup::Backup),
    Restore(backup::Restore),
    Settings(settings::SettingsCommand),
    Setup(lifecycle::Setup),
    Doctor(lifecycle::Doctor),
    Update(lifecycle::Update),
    News(lifecycle::News),
    Uninstall(lifecycle::Uninstall),
    /// The full-screen view; plain keynook opens it too.
    Ui,
    /// Print a completion script for zsh, bash, fish or PowerShell.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    #[command(name = "__clipboard", hide = true)]
    Clipboard(keys::ClipboardHelper),
    /// What the shell block and the login item run.
    #[command(name = "__shared", hide = true)]
    Shared(share::SharedHelper),
    /// What the .env file service runs.
    #[command(name = "__serve", hide = true)]
    Serve(serve::Serve),
    #[command(name = "__check-updates", hide = true)]
    CheckUpdates,
    /// Removes what older versions left; the update runs it with the new program.
    #[command(name = "__upgrade", hide = true)]
    Upgrade,
}

impl Command {
    fn run(&self) -> Outcome {
        match self {
            Self::Run(c) => c.run(),
            Self::Status(c) => c.run(),
            Self::Profile(c) => c.run(),
            Self::Shell(c) => c.run(),
            Self::EnvFile(c) => c.run(),
            Self::Add(c) => c.run(),
            Self::Set(c) => c.run(),
            Self::Rename(c) => c.run(),
            Self::Remove(c) => c.run(),
            Self::List(c) => c.run(),
            Self::Copy(c) => c.run(),
            Self::Get(c) => c.run(),
            Self::Need(c) => c.run(),
            Self::Use(c) => c.run(),
            Self::Share(c) => c.run(),
            Self::Unshare(c) => c.run(),
            Self::Export(c) => c.run(),
            Self::Scan(c) => c.run(),
            Self::Backup(c) => c.run(),
            Self::Restore(c) => c.run(),
            Self::Settings(c) => c.run(),
            Self::Setup(c) => c.run(),
            Self::Doctor(c) => c.run(),
            Self::Update(c) => c.run(),
            Self::News(c) => c.run(),
            Self::Uninstall(c) => c.run(),
            Self::Ui => ui::run(),
            Self::Completions { shell } => {
                let mut script = Vec::new();
                clap_complete::generate(*shell, &mut Cli::command(), "keynook", &mut script);
                terminal::print(&String::from_utf8_lossy(&script));
                Ok(())
            }
            Self::Clipboard(c) => c.run(),
            Self::Shared(c) => c.run(),
            Self::Serve(c) => c.run(),
            Self::CheckUpdates => updates::check_now().map_err(Failure::from),
            // upgrade_if_due already ran before this command.
            Self::Upgrade => Ok(()),
        }
    }

    /// Commands that print no update notices and start no check: their output is read by
    /// programs, or they run in the background.
    fn is_quiet(&self) -> bool {
        matches!(
            self,
            Self::Run(_)
                | Self::EnvFile(_)
                | Self::Update(_)
                | Self::CheckUpdates
                | Self::Upgrade
                | Self::Ui
                | Self::News(_)
                | Self::Uninstall(_)
                | Self::Clipboard(_)
                | Self::Shared(_)
                | Self::Serve(_)
                | Self::Completions { .. }
        ) || matches!(self, Self::Status(s) if s.is_json())
            || matches!(self, Self::Share(s) if s.is_json())
            || matches!(self, Self::List(l) if l.is_json())
            || matches!(self, Self::Profile(e) if e.is_json())
            || matches!(self, Self::Settings(s) if s.is_json())
            || matches!(self, Self::Export(e) if e.is_json())
    }
}

fn main() {
    hardening::apply();
    let cli = Cli::parse();
    // Only the number, as release checks and the Homebrew formula's test read it.
    if cli.version {
        outln!("{VERSION}");
        return;
    }
    let command = cli.command.unwrap_or(Command::Ui);
    #[cfg(windows)]
    updates::remove_replaced_program();
    let uninstalling = matches!(command, Command::Uninstall(_));
    if !uninstalling
        && !matches!(
            command,
            Command::Clipboard(_)
                | Command::Shared(_)
                | Command::Serve(_)
                | Command::Completions { .. }
        )
    {
        lifecycle::upgrade_if_due(&Context::current());
    }
    let result = command.run();
    // Nothing may write Keynook's files back after an uninstall.
    if !uninstalling && !command.is_quiet() {
        updates::after_command();
    }
    if let Err(failure) = result {
        std::process::exit(report(failure));
    }
}

/// Explains a failure on stderr and returns the exit status.
fn report(failure: Failure) -> i32 {
    match failure {
        Failure::Exit(status) => status,
        Failure::Usage(message) => {
            terminal::say(&format!(
                "{} {message}",
                terminal::styled("Error:", terminal::Style::Red, terminal::Stream::Err)
            ));
            64
        }
        Failure::Error(error) => {
            terminal::say(&format!(
                "{} {}",
                terminal::styled("Error:", terminal::Style::Red, terminal::Stream::Err),
                error.message
            ));
            if let Some(hint) = error.hint {
                terminal::say(&hint);
            }
            1
        }
    }
}
