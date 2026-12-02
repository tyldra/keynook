use keynook_core::doctor::{Doctor as Checks, Level};
use keynook_core::plain_text_scan::PlainTextScan;
use keynook_core::platform::AgentStatus;
use keynook_core::shell::Shell;
use keynook_core::updates::{UpdateStore, is_newer};
use keynook_core::vault::Outcome as Published;
use keynook_core::{KeyName, KeynookError};
use time::OffsetDateTime;

use crate::context::{Context, VERSION, key_name};
use crate::terminal::{self, Style, out};
use crate::{Failure, Outcome, lifecycle, updates};

fn parse_shell(raw: &str) -> Result<Shell, String> {
    Shell::from_raw(raw).ok_or_else(|| "use zsh, bash or powershell".into())
}

/// Print the shell code that loads your keys into every shell.
///
/// Add this line to ~/.zshrc (or eval "$(keynook init bash)" to ~/.bashrc):
///
///   eval "$(keynook init zsh)"
///
/// In PowerShell, add this to $PROFILE:
///
///   keynook init powershell | Out-String | Invoke-Expression
///
/// Each new shell then sets your keys, and keynook add, set, rename and remove update the shell you
/// run them in.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Init {
    /// zsh, bash or powershell.
    #[arg(value_parser = parse_shell)]
    shell: Shell,
}

impl Init {
    pub fn run(&self) -> Outcome {
        print!("{}", self.shell.integration(&Context::current().executable));
        Ok(())
    }
}

/// Give every key to the login session, so apps you open next get them.
///
/// The login item runs this at each login. Apps already running keep the values they started with.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Publish {
    /// Print only problems.
    #[arg(long)]
    quiet: bool,
}

impl Publish {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let results = context.vault.publish_all()?;
        let (mut published, mut problems) = (0, 0);
        for result in &results {
            match &result.outcome {
                Published::Published => published += 1,
                Published::KeptOutOfApps | Published::NoApps => {}
                Published::Missing => {
                    problems += 1;
                    terminal::warn(&format!(
                        "{} has no value in the {}; not published.",
                        result.name, context.platform.store_name
                    ));
                }
                Published::Failed(error) => {
                    problems += 1;
                    terminal::warn(&format!("{}: {}", result.name, error.message));
                }
            }
        }
        if !self.quiet {
            match &context.platform.no_apps_reason {
                Some(reason) => terminal::say(reason),
                None => {
                    let keys = if published == 1 {
                        "1 key".into()
                    } else {
                        format!("{published} keys")
                    };
                    terminal::say(&format!(
                        "Published {keys}. Apps you open from now on get them."
                    ));
                }
            }
        }
        // The login item runs publish --quiet at each login: also the moment to look for a new
        // version, and to install it when automatic updates are on, as after a command.
        if self.quiet
            && !updates::is_disabled()
            && let Err(error) = updates::check_now()
        {
            terminal::warn(&error.message);
        }
        if problems > 0 {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}

/// The checks keynook doctor and the full-screen view run, for this process's environment.
pub fn checks(context: &Context) -> Vec<keynook_core::doctor::DoctorCheck> {
    let zdotdir = std::env::var("ZDOTDIR").ok();
    Checks {
        vault: &context.vault,
        login_item: context.platform.login_item.as_ref(),
        environment: &context.environment,
        executable: context.executable.clone(),
        shell: std::env::var("KEYNOOK_SHELL").ok(),
        plain_text: PlainTextScan {
            files: PlainTextScan::startup_files(&context.environment.home, zdotdir.as_deref()),
        },
        store_name: context.platform.store_name,
        no_apps_reason: context.platform.no_apps_reason.as_deref(),
    }
    .run()
}

/// Check every step from the secret store to your shell and apps, and say how to fix each problem.
#[derive(clap::Args, Debug)]
pub struct Doctor {}

impl Doctor {
    pub fn run(&self) -> Outcome {
        let checks = checks(&Context::current());
        let width = checks
            .iter()
            .map(|c| c.title.chars().count())
            .max()
            .unwrap_or(0);
        for check in &checks {
            let mark = match check.level {
                Level::Ok => out("✓", Style::Green),
                Level::Warning => out("!", Style::Yellow),
                Level::Failure => out("✗", Style::Red),
            };
            println!(
                "{mark} {}  {}",
                out(&format!("{:width$}", check.title), Style::Bold),
                check.summary
            );
            if let Some(fix) = &check.fix {
                println!(
                    "{}{}",
                    " ".repeat(width + 4),
                    out(&format!("fix: {fix}"), Style::Dim)
                );
            }
        }
        if checks.iter().any(|c| c.level == Level::Failure) {
            return Err(Failure::Exit(1));
        }
        Ok(())
    }
}

/// Manage the login item that gives your keys to apps at each login.
#[derive(clap::Args, Debug)]
pub struct Agent {
    #[command(subcommand)]
    command: Option<AgentCommand>,
}

#[derive(clap::Subcommand, Debug)]
enum AgentCommand {
    /// Install the login item and run it now.
    Install,
    /// Remove the login item.
    Uninstall,
    /// Show whether the login item is installed.
    Status,
}

impl Agent {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let item = &context.platform.login_item;
        match self.command.as_ref().unwrap_or(&AgentCommand::Status) {
            AgentCommand::Install => {
                if context.is_build_output() {
                    return Err(KeynookError::with_hint(
                        format!(
                            "This keynook is a build output ({}); the login item would break on the next build.",
                            context.executable
                        ),
                        "Install it with ./scripts/install.sh, then run its agent install.",
                    )
                    .into());
                }
                item.install(&context.executable)?;
                terminal::say(&format!(
                    "Installed. At each login, {} runs keynook publish.",
                    item.location()
                ));
            }
            AgentCommand::Uninstall => terminal::say(if item.uninstall()? {
                "Removed. Keys stay where they are; apps get them again after keynook publish."
            } else {
                "The login item wasn't installed."
            }),
            AgentCommand::Status => match item.status() {
                AgentStatus::NotInstalled => {
                    println!("Not installed. Install it with: keynook agent install")
                }
                AgentStatus::Installed { program, loaded } => {
                    println!("Installed: {}", item.location());
                    println!("Runs: {}", program.as_deref().unwrap_or("unknown"));
                    println!(
                        "{}",
                        if loaded {
                            "Loaded."
                        } else {
                            "Not loaded. Load it with: keynook agent install"
                        }
                    );
                }
            },
        }
        Ok(())
    }
}

/// Connect Keynook to your terminals and to apps.
///
/// Adds one marked line to your shell's startup file that loads Keynook's own shell file, and
/// installs the login item that gives your keys to apps at each login. The full-screen view offers
/// the same the first time it opens, and its Settings turn either one off.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Setup {
    /// Leave terminals as they are.
    #[arg(long)]
    no_terminals: bool,
    /// Leave apps as they are.
    #[arg(long)]
    no_apps: bool,
}

impl Setup {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if !self.no_terminals {
            lifecycle::set_terminals(true, &context)?;
            let setup = lifecycle::shell(&context);
            println!(
                "Terminals: new ones get your keys ({} loads {}).",
                setup.display(&setup.file),
                setup.display(&setup.script)
            );
        }
        if !self.no_apps {
            lifecycle::require_real(&context, "the login item")?;
            context.platform.login_item.install(&context.executable)?;
            match &context.platform.no_apps_reason {
                None => println!("Apps: the ones you open after login get your keys."),
                Some(_) => {
                    println!("Login item: new versions install by themselves at each logon.")
                }
            }
        }
        let store = context.preferences();
        let mut preferences = store.load();
        preferences.setup_offered = true;
        store.save(&preferences)?;
        Ok(())
    }
}

/// Remove everything Keynook added or changed, your keys included, and Keynook.
///
/// Deletes your keys from the secret store and from apps, Keynook's line in your shell startup
/// file, the login item, its settings and log, and the keynook program, with the package manager
/// that installed it (Homebrew, Scoop, APT, DNF, APK or pacman), along with its tap, bucket or
/// repository when nothing else installed needs it. Deleted keys can't be brought back: keynook
/// export keys.env saves them first.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Uninstall {
    /// Don't ask first.
    #[arg(short, long)]
    yes: bool,
}

impl Uninstall {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        if !self.yes {
            if !terminal::stdin_is_terminal() {
                return Err(Failure::usage(
                    "Pass --yes to uninstall without a terminal to ask in.",
                ));
            }
            let count = context.vault.names().map(|n| n.len()).unwrap_or(0);
            let keys = if count == 1 {
                "your key".into()
            } else {
                format!("your {count} keys")
            };
            terminal::say(&format!(
                "This deletes {keys} and everything else Keynook added, then keynook itself."
            ));
            terminal::say("Save them first with: keynook export keys.env");
            if !terminal::confirm("Uninstall Keynook?") {
                terminal::say("Nothing was changed.");
                return Ok(());
            }
        }
        lifecycle::report(lifecycle::uninstall(&context));
        Ok(())
    }
}

/// Write your keys to a .env, .json or .csv file, for a backup or another tool.
///
/// The extension picks the format: .json for {"NAME": "value"}, .csv for name,value rows, anything
/// else NAME='value' lines. The file holds values in plain text and is created readable only by
/// you; delete it when you're done. keynook import reads all three.
///
///   keynook export keys.env
///   keynook export backup.json --only OPENAI_API_KEY
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Export {
    /// The file to write.
    file: String,
    /// Export only this key. Repeat it for more.
    #[arg(long = "only")]
    only: Vec<String>,
    /// Replace the file if it exists.
    #[arg(long)]
    force: bool,
}

impl Export {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let names: Option<Vec<KeyName>> = if self.only.is_empty() {
            None
        } else {
            Some(
                self.only
                    .iter()
                    .map(|n| key_name(n))
                    .collect::<Result<_, _>>()?,
            )
        };
        let count = lifecycle::export(&context, &self.file, names, self.force)?;
        let keys = if count == 1 {
            "1 key".into()
        } else {
            format!("{count} keys")
        };
        terminal::say(&format!(
            "Exported {keys} to {}. The values are in plain text there: keep it safe, and delete it when you're done.",
            self.file
        ));
        Ok(())
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    On,
    Off,
}

/// Install the newest Keynook, or turn automatic updates on or off.
///
/// Keynook updates with the package manager that installed it: brew upgrade, scoop update, or
/// APT, DNF or APK, which ask for your password. Arch updates all its packages together, with
/// pacman -Syu. Scoop updates once this keynook has ended. A copy from the install script or by
/// hand is replaced once the download matches the checksum in a file the maintainers signed, and
/// its version (and, on macOS, its code signature).
///
/// Keynook looks for a new version at most once an hour, in the background, and says so after a
/// command you type in a terminal, never in a script; a package manager's copy hears of it a day
/// after it came out, or, from Homebrew or Scoop, when the tap or bucket has it. A copy from
/// Homebrew or the install script installs new versions by itself, during that check and at login, unless you turn that off with --auto off.
/// KEYNOOK_NO_UPDATE_CHECK=1 turns checking off.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct Update {
    /// Only say whether a newer version is out.
    #[arg(long)]
    check: bool,
    /// Install new versions by itself: on or off.
    #[arg(long, value_enum)]
    auto: Option<Switch>,
}

impl Update {
    pub fn run(&self) -> Outcome {
        let context = Context::current();
        let store = UpdateStore::new(&context.environment.config_directory);
        let mut state = store.load();
        if let Some(auto) = self.auto {
            state.automatic = auto == Switch::On;
            state.automatic_chosen = true;
            store.save(&state)?;
            if auto == Switch::Off {
                terminal::say(
                    "Automatic updates off. Keynook still tells you when a new version is out.",
                );
            } else if let Some(reason) = updates::installation(&context).no_automatic_updates() {
                terminal::say(&format!(
                    "Automatic updates on, but not for this copy. {reason} Keynook tells you when a new version is out."
                ));
            } else {
                terminal::say("Automatic updates on: Keynook installs new versions by itself.");
            }
            return Ok(());
        }
        let release = updates::latest()?;
        state.record(&release, OffsetDateTime::now_utc());
        let _ = store.save(&state);
        let installation = updates::installation(&context);
        if !is_newer(&release.version, VERSION) {
            terminal::say(&format!("Keynook {VERSION} is the newest version."));
            return Ok(());
        }
        if self.check {
            terminal::say(&format!(
                "Keynook {} is out; you have {VERSION}. {}",
                release.version,
                installation.how_to_update()
            ));
            return Ok(());
        }
        updates::install_release(&release, &context)?;
        Ok(())
    }
}

/// Show news from the Keynook maintainers, such as steps after a change.
///
/// Keynook reads a signed file from its repository with every update check, and shows a message
/// after a command at most once a day. This shows every message that applies now.
#[derive(clap::Args, Debug)]
#[command(verbatim_doc_comment)]
pub struct News {}

impl News {
    pub fn run(&self) -> Outcome {
        let (config, context) = updates::remote();
        let items = config.items_for(&context, None);
        if items.is_empty() {
            println!("No news.");
            return Ok(());
        }
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                println!();
            }
            for line in item.lines() {
                println!("{line}");
            }
        }
        Ok(())
    }
}
