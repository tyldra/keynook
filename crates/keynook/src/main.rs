//! keynook: keeps API keys in your system's secret store and hands them to your shells, apps
//! and scripts.

mod clipboard;
mod context;
mod hardening;
mod input;
mod installers;
mod keys;
mod lifecycle;
mod profile;
mod profiles_cmd;
mod projects;
mod setup;
mod terminal;
mod ui;
mod updates;
mod use_cmds;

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

const GROUPS: &str = "\x1b[1;4mKeys:\x1b[0m
  list      Show each key, a hint to recognise its value, and where it goes.
  add       Store a new key and give it to your shells and apps.
  set       Replace a key's value.
  scope     Show or change where a key goes.
  rename    Give a key a new name, keeping its value.
  remove    Delete a key from the secret store and from apps.
  import    Add keys from a .env, .json or .csv file, or a shell startup file.

\x1b[1;4mUse:\x1b[0m
  get       Print one key's value, for scripts: $(keynook get NAME).
  copy      Copy a key's value to the clipboard, and clear it again after a while.
  run       Run one command with your keys in its environment.
  env       Write your keys as shell exports, a .env file or JSON.

\x1b[1;4mProjects:\x1b[0m
  project   Show which key fills each name the project here reads.
  allow     Let the .keynook here give its names to terminals and keynook run.
  deny      Stop the .keynook here from giving its names to terminals.
  profile   Show or switch the profile, like dev or prod.
  profiles  Make, rename and delete profiles, and choose the keys in each.

\x1b[1;4mSetup:\x1b[0m
  setup     Connect Keynook to your terminals and to apps.
  init      Print the shell code that loads your keys into every shell.
  agent     Manage the login item that gives your keys to apps at each login.
  publish   Give every key to the login session, so apps you open next get them.
  doctor    Check every step from the secret store to your shell and apps.
  update    Install the newest Keynook, or turn automatic updates on or off.
  news      Show news from the Keynook maintainers.
  export    Write your keys to a .env, .json or .csv file.
  uninstall Remove everything Keynook added or changed, and Keynook.
  ui        Open the full-screen key manager. Plain keynook opens it too.";

/// Keep API keys in your system's secret store and hand them to your shells, apps and scripts.
///
/// Run keynook on its own for the full-screen manager. Values live only in your system's secret
/// store (the Keychain on macOS, the Secret Service on Linux, Credential Manager on Windows), and
/// Keynook passes them on:
///
///   Shells    keynook setup connects new terminals (one marked line in your shell's startup file).
///   Apps      keynook setup also adds a login item that gives them to the apps you open
///             (macOS and Linux).
///   Commands  keynook run -- <command> starts one command with them.
///   Projects  a .keynook file lists the names a project reads; keynook allow loads them in its
///             folder, and keynook profile prod fills NAME from the key you put in prod.
///
/// A key's scope narrows that: keynook scope NAME shells keeps it out of apps, and keynook scope
/// NAME on-demand gives it only to commands that name it.
///
/// Keynook never prints a value unless you ask: get and env write to a pipe or a file, and need
/// --reveal to write to the terminal.
#[derive(Parser, Debug)]
#[command(
    name = "keynook",
    verbatim_doc_comment,
    disable_version_flag = true,
    disable_help_subcommand = true,
    help_template = "{about-with-newline}\n{usage-heading} {usage}\n\n{before-help}\n\n\x1b[1;4mOptions:\x1b[0m\n{options}{after-help}",
    before_help = GROUPS,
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
    #[command(visible_alias = "ls")]
    List(keys::List),
    Add(keys::Add),
    #[command(visible_alias = "edit")]
    Set(keys::Set),
    Scope(keys::Scope),
    Rename(keys::Rename),
    #[command(visible_aliases = ["rm", "delete"])]
    Remove(keys::Remove),
    Import(keys::Import),
    Get(use_cmds::Get),
    Copy(use_cmds::Copy),
    Run(use_cmds::Run),
    Env(use_cmds::Env),
    Project(projects::ProjectCommand),
    Allow(projects::Allow),
    Deny(projects::Deny),
    Profile(projects::ProfileCommand),
    Profiles(profiles_cmd::ProfilesCommand),
    Setup(setup::Setup),
    Init(setup::Init),
    Agent(setup::Agent),
    #[command(visible_alias = "load")]
    Publish(setup::Publish),
    Doctor(setup::Doctor),
    Update(setup::Update),
    News(setup::News),
    Export(setup::Export),
    Uninstall(setup::Uninstall),
    Ui(ui::Ui),
    /// Print a completion script for zsh, bash, fish or PowerShell.
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    #[command(name = "__clipboard", hide = true)]
    Clipboard(use_cmds::ClipboardHelper),
    #[command(name = "__check-updates", hide = true)]
    CheckUpdates,
}

impl Command {
    /// Commands after which every open terminal should load its keys again.
    fn changes_keys(&self) -> bool {
        match self {
            Self::Add(_)
            | Self::Set(_)
            | Self::Scope(_)
            | Self::Rename(_)
            | Self::Remove(_)
            | Self::Import(_) => true,
            Self::Profile(_) | Self::Allow(_) | Self::Deny(_) | Self::Ui(_) => true,
            Self::Project(project) => project.changes_keys(),
            Self::Profiles(profiles) => profiles.changes_keys(),
            _ => false,
        }
    }

    fn run(&self) -> Outcome {
        match self {
            Self::List(c) => c.run(),
            Self::Add(c) => c.run(),
            Self::Set(c) => c.run(),
            Self::Scope(c) => c.run(),
            Self::Rename(c) => c.run(),
            Self::Remove(c) => c.run(),
            Self::Import(c) => c.run(),
            Self::Get(c) => c.run(),
            Self::Copy(c) => c.run(),
            Self::Run(c) => c.run(),
            Self::Env(c) => c.run(),
            Self::Project(c) => c.run(),
            Self::Allow(c) => c.run(),
            Self::Deny(c) => c.run(),
            Self::Profile(c) => c.run(),
            Self::Profiles(c) => c.run(),
            Self::Setup(c) => c.run(),
            Self::Init(c) => c.run(),
            Self::Agent(c) => c.run(),
            Self::Publish(c) => c.run(),
            Self::Doctor(c) => c.run(),
            Self::Update(c) => c.run(),
            Self::News(c) => c.run(),
            Self::Export(c) => c.run(),
            Self::Uninstall(c) => c.run(),
            Self::Ui(c) => c.run(),
            Self::Completions { shell } => {
                clap_complete::generate(
                    *shell,
                    &mut Cli::command(),
                    "keynook",
                    &mut std::io::stdout(),
                );
                Ok(())
            }
            Self::Clipboard(c) => c.run(),
            Self::CheckUpdates => updates::check_now().map_err(Failure::from),
        }
    }

    /// Commands that never print update notices or start a check.
    fn is_quiet(&self) -> bool {
        matches!(
            self,
            Self::Update(_)
                | Self::CheckUpdates
                | Self::Ui(_)
                | Self::Init(_)
                | Self::News(_)
                | Self::Uninstall(_)
                | Self::Clipboard(_)
                | Self::Completions { .. }
        )
    }
}

fn main() {
    hardening::apply();
    let cli = Cli::parse();
    // Only the number, as release checks and the Homebrew formula's test read it.
    if cli.version {
        println!("{VERSION}");
        return;
    }
    let command = cli.command.unwrap_or(Command::Ui(ui::Ui::default()));
    #[cfg(windows)]
    updates::remove_replaced_program();
    let uninstalling = matches!(command, Command::Uninstall(_));
    if !uninstalling && !matches!(command, Command::Clipboard(_)) {
        // After an upgrade, new terminals load this version's shell code.
        let context = Context::current();
        lifecycle::refresh_shell_files(&context);
        context.remove_old_access_log();
    }
    let result = command.run();
    if result.is_ok() && command.changes_keys() {
        Context::current().keys_changed();
    }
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
