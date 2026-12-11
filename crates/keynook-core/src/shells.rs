//! Projects whose keys load in the shells inside them, with no command in front.
//!
//! `shells` in Keynook's folder lists each such project's folder after a stamp, one per line.
//! The stamp changes whenever what a project loads may have: a key added or changed, another
//! environment chosen. The shell block's hook runs before each prompt and matches the current
//! folder against the list with shell builtins only, so outside those projects it costs
//! nothing. Keynook runs only when the match or its stamp differs from what the shell loaded
//! last: on entering a project, leaving it, or after a change.

use std::path::{Path, PathBuf};

use crate::error::{KeynookError, Result};
use crate::paths::KeynookEnvironment;
use crate::private_files::write_private;
use crate::shared::Shell;
use crate::{KeyName, SecretValue};

/// What the shell loaded last: `<folder>:<stamp>` of the project, empty outside one.
pub const STATE: &str = "__KEYNOOK_HERE";
/// The names it loaded, space-separated, so leaving takes exactly those out again.
pub const NAMES: &str = "__KEYNOOK_HERE_NAMES";
/// What the shell recorded before this run of the hook, handed to Keynook only for the run,
/// so it knows the shell has just entered a project.
pub const FROM: &str = "__KEYNOOK_FROM";

pub fn file(environment: &KeynookEnvironment) -> PathBuf {
    environment.config_directory.join("shells")
}

/// Writes the list with a fresh stamp, or deletes it when no project loads its keys.
pub fn write(environment: &KeynookEnvironment, roots: &[PathBuf]) -> Result<()> {
    let file = file(environment);
    if roots.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(KeynookError::new(
                format!("Couldn't delete {}: {error}", file.display()),
            )),
            _ => Ok(()),
        };
    }
    let stamp = crate::shared::new_token();
    let text: String = roots
        .iter()
        .map(|root| format!("{stamp} {}\n", root.display()))
        .collect();
    write_private(&file, text.as_bytes())
        .map_err(|error| KeynookError::new(format!("Couldn't save {}: {error}", file.display())))
}

/// Whether any project loads its keys in shells, so the block must stay.
pub fn any(environment: &KeynookEnvironment) -> bool {
    std::fs::metadata(file(environment)).is_ok_and(|m| m.len() > 0)
}

/// The listed project `folder` is in, as the hook finds it: the first line whose folder is
/// `folder` or holds it. Returns the state the hook records, and the project's folder.
pub fn find(environment: &KeynookEnvironment, folder: &Path) -> Option<(String, PathBuf)> {
    let text = std::fs::read_to_string(file(environment)).ok()?;
    // By component, so it holds for either separator: on Windows a folder is `C:\\a\\b`.
    text.lines().find_map(|line| {
        let (stamp, root) = line.trim().split_once(' ')?;
        let root = root.trim();
        (!root.is_empty() && folder.starts_with(root))
            .then(|| (format!("{root}:{stamp}"), PathBuf::from(root)))
    })
}

/// What the hook evaluates. Takes out the names loaded before (`previous`), except those in
/// `values`, the keys of the project the shell is in now; `restore` puts shared keys a
/// project had covered back to their shared value. Then records `state`.
pub fn script(
    shell: Shell,
    previous: &[KeyName],
    restore: &[(KeyName, SecretValue)],
    values: &[(KeyName, SecretValue)],
    state: &str,
) -> String {
    let keep = |name: &KeyName| {
        values.iter().any(|(n, _)| n == name) || restore.iter().any(|(n, _)| n == name)
    };
    let mut out = String::new();
    for name in previous.iter().filter(|name| !keep(name)) {
        out.push_str(&unset(shell, name.as_str()));
    }
    out.push_str(&crate::shared::exports(shell, restore, None));
    out.push_str(&crate::shared::exports(shell, values, None));
    let names = values
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if state.is_empty() {
        out.push_str(&unset(shell, STATE));
        out.push_str(&unset(shell, NAMES));
    } else {
        out.push_str(&assign(shell, STATE, state));
        out.push_str(&assign(shell, NAMES, &names));
    }
    out
}

fn unset(shell: Shell, name: &str) -> String {
    match shell {
        Shell::Zsh | Shell::Bash => format!("unset {name}\n"),
        Shell::Fish => format!("set -e {name}\n"),
        Shell::PowerShell => format!("Remove-Item Env:{name} -ErrorAction SilentlyContinue\n"),
    }
}

fn assign(shell: Shell, name: &str, value: &str) -> String {
    match shell {
        Shell::Zsh | Shell::Bash => format!("export {name}='{}'\n", value.replace('\'', "'\\''")),
        Shell::Fish => format!(
            "set -gx {name} '{}'\n",
            value.replace('\\', "\\\\").replace('\'', "\\'")
        ),
        Shell::PowerShell => format!("$env:{name} = '{}'\n", value.replace('\'', "''")),
    }
}

/// The part of the shell block that loads a project's keys inside it: a function run before
/// each prompt. PowerShell has none yet.
pub fn hook(shell: Shell, launcher: &str, list: &Path) -> Option<String> {
    let list = list.to_string_lossy();
    match shell {
        Shell::Zsh | Shell::Bash => {
            let guard = if launcher == "keynook" {
                "  command -v keynook >/dev/null 2>&1 || return 0\n"
            } else {
                ""
            };
            let register = if shell == Shell::Zsh {
                "autoload -Uz add-zsh-hook 2>/dev/null && add-zsh-hook precmd __keynook_here"
            } else {
                "case \";${PROMPT_COMMAND-};\" in *\";__keynook_here;\"*) ;; *) PROMPT_COMMAND=\"__keynook_here${PROMPT_COMMAND:+;$PROMPT_COMMAND}\" ;; esac"
            };
            Some(format!(
                "__keynook_here() {{\n  local __s __r __m= __p=\"${{{STATE}-}}\"\n  {{ while read -r __s __r; do\n      [ -n \"$__r\" ] || continue\n      case \"$PWD/\" in \"$__r\"/*) __m=\"$__r:$__s\"; break ;; esac\n    done < {list}; }} 2>/dev/null\n  [ \"$__m\" = \"$__p\" ] && return 0\n  export {STATE}=\"$__m\"\n{guard}  eval \"$({FROM}=\"$__p\" {launcher} __shared here {name})\"\n}}\n{register}",
                list = quote(&list),
                name = shell.name(),
            ))
        }
        Shell::Fish => Some(format!(
            "function __keynook_here --on-event fish_prompt\n    set -l m\n    if test -r {list}\n        while read -l s r\n            test -n \"$r\"; or continue\n            if test (string sub -l (string length -- \"$r/\") -- \"$PWD/\") = \"$r/\"\n                set m \"$r:$s\"\n                break\n            end\n        end < {list}\n    end\n    set -l p \"${STATE}\"\n    test \"$m\" = \"$p\"; and return 0\n    set -gx {STATE} \"$m\"\n    env {FROM}=\"$p\" {launcher} __shared here fish | source\nend",
            list = fish_quote(&list),
        )),
        Shell::PowerShell => None,
    }
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn fish_quote(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(raw: &str) -> KeyName {
        KeyName::new(raw).unwrap()
    }

    fn value(raw: &str) -> SecretValue {
        SecretValue::new(raw).unwrap()
    }

    #[test]
    fn leaving_takes_out_what_was_loaded_and_puts_shared_keys_back() {
        let script = script(
            Shell::Zsh,
            &[name("DATABASE_URL"), name("OPENAI_API_KEY")],
            &[(name("OPENAI_API_KEY"), value("sk-shared-1"))],
            &[],
            "",
        );
        assert_eq!(
            script,
            "unset DATABASE_URL\nexport OPENAI_API_KEY='sk-shared-1'\nunset __KEYNOOK_HERE\nunset __KEYNOOK_HERE_NAMES\n"
        );
    }

    #[test]
    fn entering_loads_the_keys_and_records_them() {
        let script = script(
            Shell::Fish,
            &[],
            &[],
            &[(name("DATABASE_URL"), value("postgres://qa"))],
            "/p:abc",
        );
        assert_eq!(
            script,
            "set -gx DATABASE_URL 'postgres://qa'\nset -gx __KEYNOOK_HERE '/p:abc'\nset -gx __KEYNOOK_HERE_NAMES 'DATABASE_URL'\n"
        );
    }

    /// Runs the hook in a real shell through a few folder changes, with a stand-in for
    /// Keynook that counts its runs. Says how many times it ran after each step.
    #[cfg(unix)]
    /// How many times the hook ran Keynook after each step, and the stamp the shell had
    /// recorded before each run.
    fn hook_runs(shell: Shell, program: &str) -> Option<(Vec<usize>, Vec<String>)> {
        use std::os::unix::fs::PermissionsExt;
        if std::process::Command::new(program)
            .arg("-c")
            .arg("true")
            .output()
            .is_err()
        {
            return None;
        }
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("my shop");
        std::fs::create_dir_all(project.join("src")).unwrap();
        let list = folder.path().join("shells");
        std::fs::write(&list, format!("stamp1 {}\n", project.display())).unwrap();
        let count = folder.path().join("count");
        let froms = folder.path().join("froms");
        let fake = folder.path().join("keynook");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho x >> '{}'\necho \"${{{FROM}-}}\" >> '{}'\n",
                count.display(),
                froms.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let hook = hook(shell, &format!("'{}'", fake.display()), &list).unwrap();
        let other = folder.path().display().to_string();
        let shop = project.display().to_string();
        let restamp = format!("echo 'stamp2 {shop}' > '{}'", list.display());
        let steps = [
            format!("cd '{shop}/src'"),
            "true".to_owned(),
            format!("cd '{shop}'"),
            restamp,
            format!("cd '{other}'"),
            "true".to_owned(),
        ];
        let mut script = format!("{hook}\n");
        for step in &steps {
            script.push_str(&format!(
                "{step}\n__keynook_here\nwc -l < '{}' 2>/dev/null | tr -d ' ' || echo 0\necho\n",
                count.display()
            ));
        }
        let output = std::process::Command::new(program)
            .arg("-c")
            .arg(&script)
            .env_remove(STATE)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let runs = text
            .split_whitespace()
            .map(|n| n.parse().unwrap_or(0))
            .collect();
        let froms = std::fs::read_to_string(&froms)
            .unwrap_or_default()
            .lines()
            .map(|line| {
                line.rsplit_once(':')
                    .map_or("", |(_, stamp)| stamp)
                    .to_owned()
            })
            .collect();
        Some((runs, froms))
    }

    #[cfg(unix)]
    #[test]
    fn the_hook_asks_keynook_only_on_entering_leaving_or_a_change() {
        for (shell, program) in [(Shell::Zsh, "zsh"), (Shell::Bash, "bash")] {
            let Some((runs, froms)) = hook_runs(shell, program) else {
                continue;
            };
            assert_eq!(
                runs,
                vec![1, 1, 1, 2, 3, 3],
                "{program}: enter, stay, move inside, restamp, leave, stay out"
            );
            assert_eq!(
                froms,
                vec!["", "stamp1", "stamp2"],
                "{program}: Keynook hears where the shell was, so it knows when it entered"
            );
        }
    }
}
