//! Setting Keynook up, writing keys out, and taking it all away again, shared by the commands
//! and the full-screen view.

use std::collections::BTreeSet;
use std::path::Path;

use keynook_core::apps_profile::OverrideLog;
use keynook_core::key_file::KeyFileFormat;
use keynook_core::shell::{ShellSetup, StartupFiles, hand_written_lines};
use keynook_core::updates::Installation;
use keynook_core::{KeyName, KeynookError};

use crate::context::{Context, VERSION};
use crate::keys::expand_tilde;
use crate::terminal;

/// Where each shell's startup file is. Asking PowerShell for $PROFILE takes a moment, so only
/// what changes startup files asks.
fn startup_files(ask_powershell: bool) -> StartupFiles {
    StartupFiles {
        zdotdir: std::env::var("ZDOTDIR").ok(),
        powershell_profile: if ask_powershell {
            powershell_profile()
        } else {
            None
        },
    }
}

/// `$PROFILE` as PowerShell itself reports it, which follows a moved Documents folder.
fn powershell_profile() -> Option<std::path::PathBuf> {
    for program in ["pwsh", "powershell"] {
        let Ok(output) = std::process::Command::new(program)
            .args(["-NoProfile", "-NonInteractive", "-Command", "$PROFILE"])
            .output()
        else {
            continue;
        };
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() && !text.is_empty() {
            return Some(text.into());
        }
    }
    None
}

pub fn shells(context: &Context, ask_powershell: bool) -> Vec<ShellSetup> {
    ShellSetup::all(
        &context.environment.home,
        &context.environment.config_directory,
        &startup_files(ask_powershell),
    )
}

/// The shell this person uses, whose startup file Keynook connects.
pub fn shell(context: &Context) -> ShellSetup {
    ShellSetup::preferred(
        &context.environment.home,
        &context.environment.config_directory,
        &startup_files(cfg!(windows) || std::env::var("SHELL").is_ok_and(|s| s.ends_with("/pwsh"))),
        std::env::var("SHELL").ok().as_deref(),
    )
}

/// Stops a preview copy from changing what belongs to the real Keynook.
pub fn require_real(context: &Context, what: &str) -> Result<(), KeynookError> {
    if !context.environment.is_preview() {
        return Ok(());
    }
    Err(KeynookError::new(format!(
        "This copy keeps its own keys ({}), so it leaves {what} to the real Keynook.",
        context.environment.service_prefix
    )))
}

pub fn set_terminals(on: bool, context: &Context) -> Result<(), KeynookError> {
    require_real(context, "your shell startup file")?;
    if on {
        shell(context).install(&context.executable, VERSION)
    } else {
        for setup in shells(context, true) {
            setup.uninstall()?;
        }
        Ok(())
    }
}

/// Keeps Keynook's shell files current after an upgrade; quick when nothing changed.
pub fn refresh_shell_files(context: &Context) {
    for setup in shells(context, false) {
        setup.refresh(&context.executable, VERSION);
    }
}

/// Writes every key, or `only` these, to `path` in the format its extension names, readable
/// only by its owner. Refuses to replace a file unless `replace`.
pub fn export(
    context: &Context,
    path: &str,
    only: Option<Vec<KeyName>>,
    replace: bool,
) -> Result<usize, KeynookError> {
    let names = match only {
        Some(names) => names,
        None => context.vault.names()?,
    };
    if names.is_empty() {
        return Err(KeynookError::new("There are no keys to export."));
    }
    let entries = names
        .into_iter()
        .map(|name| context.vault.value(&name).map(|value| (name, value)))
        .collect::<Result<Vec<_>, _>>()?;
    let file = expand_tilde(path);
    if file.exists() && !replace {
        return Err(KeynookError::with_hint(
            format!("{path} already exists."),
            "Choose another name, or pass --force to replace it.",
        ));
    }
    let text = KeyFileFormat::of(path).render(&entries);
    write_private_new(&file, text.as_bytes())
        .map_err(|error| KeynookError::new(format!("Couldn't write {path}: {error}")))?;
    Ok(entries.len())
}

/// Created readable only by its owner before any value is written into it.
fn write_private_new(file: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(file);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(file)?.write_all(contents)
}

/// Removes everything Keynook added or changed, then the program, and says what it did. Each
/// step goes on when one before it fails, and the failures are reported.
/// One uninstall step: given the problems so far, it returns the line saying what it did, if any.
type Step<'a> = dyn FnMut(&mut Vec<String>) -> Result<Option<String>, KeynookError> + 'a;

pub fn uninstall(context: &Context) -> (Vec<String>, Vec<String>) {
    let mut done = Vec::new();
    let mut problems = Vec::new();
    let preview = context.environment.is_preview();
    let mut step = |what: &str, body: &mut Step| match body(&mut problems) {
        Ok(Some(line)) => done.push(line),
        Ok(None) => {}
        Err(error) => problems.push(format!("{what}: {}", error.message)),
    };
    step("Login item", &mut |_| {
        if preview {
            return Ok(None);
        }
        Ok(context
            .platform
            .login_item
            .uninstall()?
            .then(|| "Removed the login item.".to_owned()))
    });
    if !preview {
        for setup in shells(context, true) {
            let shown = setup.display(&setup.file);
            step(&shown.clone(), &mut |problems| {
                let changed = setup.uninstall()?;
                let text = std::fs::read_to_string(
                    std::fs::canonicalize(&setup.file).unwrap_or(setup.file.clone()),
                )
                .unwrap_or_default();
                if let Some(line) = hand_written_lines(&text).first() {
                    problems.push(format!(
                        "{shown} still runs keynook on a line you wrote; delete it: {line}"
                    ));
                }
                Ok(changed.then(|| format!("Removed Keynook's line from {shown}.")))
            });
        }
    }
    step("Keys", &mut |_| {
        let mut names: BTreeSet<String> = context
            .vault
            .names()
            .unwrap_or_default()
            .iter()
            .map(|n| n.to_string())
            .collect();
        // Items left in the store without a registry entry go too, and names a profile gave apps.
        names.extend(context.vault.store.stored_names().unwrap_or_default());
        names.extend(
            OverrideLog::new(&context.environment.config_directory)
                .load()
                .iter()
                .map(|n| n.to_string()),
        );
        let mut removed = 0;
        for raw in names {
            let Ok(name) = KeyName::new(&raw) else {
                continue;
            };
            if let Some(session) = &context.vault.session {
                let _ = session.unset(&name);
            }
            if context.vault.store.remove_value(&name).unwrap_or(false) {
                removed += 1;
            }
        }
        let place = context.platform.store_name;
        Ok((removed > 0).then(|| {
            let keys = if removed == 1 {
                "1 key".into()
            } else {
                format!("{removed} keys")
            };
            if context.vault.gives_apps_keys() {
                format!("Deleted {keys} from the {place} and from apps.")
            } else {
                format!("Deleted {keys} from the {place}.")
            }
        }))
    });
    step("Settings", &mut |_| {
        let directory = &context.environment.config_directory;
        if !directory.exists() {
            return Ok(None);
        }
        std::fs::remove_dir_all(directory).map_err(|e| KeynookError::new(e.to_string()))?;
        if cfg!(target_os = "macos") {
            let _ = std::fs::remove_file(context.environment.home.join("Library/Logs/keynook.log"));
        }
        Ok(Some(
            "Removed Keynook's settings, log and shell files.".into(),
        ))
    });
    step("Program", &mut |_| {
        if preview {
            return Ok(Some(format!(
                "Left the program, your shell and the login item: this copy ({}) is a preview.",
                context.environment.service_prefix
            )));
        }
        match Installation::of(Path::new(&context.executable)) {
            Installation::Homebrew { brew } => {
                remove_with_homebrew(&brew)?;
                Ok(Some("Uninstalled keynook with Homebrew.".into()))
            }
            Installation::Manual(binary) => {
                remove_program(&binary)?;
                Ok(Some(format!("Deleted {}.", binary.display())))
            }
        }
    });
    (done, problems)
}

/// Windows can't delete a running program, so it moves aside and goes at the next restart.
fn remove_program(binary: &Path) -> Result<(), KeynookError> {
    if cfg!(windows) {
        let aside = binary.with_extension("old");
        std::fs::rename(binary, &aside).map_err(|e| KeynookError::new(e.to_string()))?;
        return Ok(());
    }
    std::fs::remove_file(binary).map_err(|e| KeynookError::new(e.to_string()))
}

/// brew uninstall and cleanup, and the tap when nothing else installed comes from it.
fn remove_with_homebrew(brew: &Path) -> Result<(), KeynookError> {
    let run = |arguments: &[&str]| {
        std::process::Command::new(brew)
            .args(arguments)
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ENV_HINTS", "1")
            .output()
    };
    let result = run(&["uninstall", "--formula", "keynook"])
        .map_err(|e| KeynookError::new(e.to_string()))?;
    if !result.status.success() {
        return Err(KeynookError::new(format!(
            "brew uninstall keynook failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    let _ = run(&["cleanup", "--prune=all", "keynook"]);
    let tap = "tyldra/tools";
    let Ok(listed) = run(&["info", "--json=v2", "--installed"]) else {
        return Ok(());
    };
    let Ok(info) = serde_json::from_slice::<serde_json::Value>(&listed.stdout) else {
        return Ok(());
    };
    let still = ["formulae", "casks"].iter().any(|kind| {
        info.get(kind)
            .and_then(|v| v.as_array())
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|item| item.get("tap").and_then(|t| t.as_str()) == Some(tap))
            })
    });
    if !still {
        let _ = run(&["untap", tap]);
    }
    Ok(())
}

pub fn report((done, problems): (Vec<String>, Vec<String>)) {
    for line in &done {
        println!("{line}");
    }
    for problem in &problems {
        terminal::warn(problem);
    }
    if problems.is_empty() {
        println!(
            "Keynook is uninstalled. Open terminals and running apps keep keys they already had until they restart."
        );
    }
}
