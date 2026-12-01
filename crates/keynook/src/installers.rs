//! Updating and removing keynook through the package manager that installed it, so the
//! manager's own records stay true: a removed program it still lists, or a new version it
//! didn't install, breaks its next install or upgrade.
//!
//! Windows can't replace or delete a running program, so on Windows Scoop and winget run once
//! this keynook has ended, from a hidden PowerShell that waits for it.

use std::process::{Command, Stdio};

use keynook_core::KeynookError;
use keynook_core::updates::{Installation, WINGET_ID};

use crate::terminal;
use crate::updates::run;

/// The site the APT and DNF repositories are served from.
const PACKAGES_SITE: &str = "tyldra.github.io/packages";
/// What the install steps in the README add for APT.
const APT_SOURCE: &str = "/etc/apt/sources.list.d/tyldra.sources";
const APT_KEY: &str = "/etc/apt/keyrings/tyldra.asc";
/// What they add for DNF.
const DNF_REPO: &str = "/etc/yum.repos.d/tyldra.repo";
/// Every Tyldra package names Tyldra as its maintainer (Debian) or vendor (RPM); the
/// repository goes only once none is left.
const PUBLISHER: &str = "Tyldra";

/// How an update or an uninstall went.
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    /// Finished.
    Now,
    /// Runs once this keynook has ended.
    WhenKeynookEnds,
}

/// Updates keynook with its package manager. `quiet` is the login item's automatic update,
/// which never asks for a password: APT and DNF updates wait for keynook update, or the
/// system's own updates.
pub fn update(installation: &Installation, quiet: bool) -> Result<Option<Done>, KeynookError> {
    match installation {
        Installation::Homebrew { brew } => {
            // brew upgrade only sees a new version once the tap is up to date.
            run(brew, &["update", "--quiet"], quiet)?;
            run(brew, &["upgrade", "--formula", "keynook"], quiet)?;
            Ok(Some(Done::Now))
        }
        Installation::Scoop { scoop, .. } => {
            let scoop = powershell_quote(&scoop.to_string_lossy());
            // scoop update first fetches the buckets, so it sees the new version.
            after_exit(&format!("& {scoop} update\n& {scoop} update keynook\n"))?;
            Ok(Some(Done::WhenKeynookEnds))
        }
        Installation::Winget { .. } => {
            after_exit(&format!(
                "winget upgrade --id {WINGET_ID} --exact --silent --disable-interactivity --accept-source-agreements --accept-package-agreements\n"
            ))?;
            Ok(Some(Done::WhenKeynookEnds))
        }
        Installation::Deb if !quiet => {
            as_root("apt-get", &["update", "--quiet"])?;
            as_root(
                "apt-get",
                &["install", "--only-upgrade", "--yes", "keynook"],
            )?;
            Ok(Some(Done::Now))
        }
        Installation::Rpm if !quiet => {
            as_root(dnf()?, &["upgrade", "--refresh", "--assumeyes", "keynook"])?;
            Ok(Some(Done::Now))
        }
        Installation::Deb | Installation::Rpm => Ok(None),
        Installation::Manual(_) => Err(KeynookError::new(
            "A copy installed by hand has no package manager to update it.",
        )),
    }
}

/// Removes keynook with its package manager, and the bucket or repository Keynook's install
/// steps added once no other Tyldra package needs it. Returns the line saying what it did.
pub fn uninstall(installation: &Installation) -> Result<String, KeynookError> {
    match installation {
        Installation::Homebrew { brew } => {
            homebrew_uninstall(brew)?;
            Ok("Uninstalled keynook with Homebrew.".into())
        }
        Installation::Scoop { scoop, bucket } => {
            after_exit(&scoop_uninstall_script(
                &scoop.to_string_lossy(),
                bucket.as_deref(),
            ))?;
            Ok("Keynook goes with scoop uninstall as soon as this keynook ends.".into())
        }
        Installation::Winget { package } => {
            // By product code, the name winget gave the install, which also finds a copy
            // installed from a manifest file, whose package has no source.
            after_exit(&format!(
                "winget uninstall --product-code {} --exact --silent --disable-interactivity --accept-source-agreements\n",
                powershell_quote(package)
            ))?;
            Ok("Keynook goes with winget uninstall as soon as this keynook ends.".into())
        }
        Installation::Deb => {
            as_root("apt-get", &["remove", "--yes", "keynook"])?;
            if !others_installed(
                "dpkg-query",
                &["--show", "--showformat", "${Package}\t${Maintainer}\n"],
            ) {
                // The package lists apt-get update fetched from the repository go too.
                as_root(
                    "sh",
                    &[
                        "-c",
                        &format!(
                            "rm -f {APT_SOURCE} {APT_KEY} /var/lib/apt/lists/{}_*",
                            PACKAGES_SITE.replace('/', "_")
                        ),
                    ],
                )?;
            }
            Ok("Uninstalled keynook with APT.".into())
        }
        Installation::Rpm => {
            // Removing needs no repository, so none is fetched: it works offline.
            as_root(
                dnf()?,
                &["remove", "--assumeyes", "--disablerepo=*", "keynook"],
            )?;
            if !others_installed(
                "rpm",
                &["--query", "--all", "--queryformat", "%{NAME}\t%{VENDOR}\n"],
            ) {
                as_root(
                    "sh",
                    &[
                        "-c",
                        &format!(
                            "rm -rf {DNF_REPO} /var/cache/dnf/tyldra* /var/cache/libdnf5/tyldra*"
                        ),
                    ],
                )?;
                // DNF imported the repository's signing key into the RPM database.
                for key in tyldra_rpm_keys() {
                    as_root("rpm", &["--erase", &key])?;
                }
            }
            Ok("Uninstalled keynook with DNF.".into())
        }
        Installation::Manual(_) => Err(KeynookError::new(
            "A copy installed by hand has no package manager to remove it.",
        )),
    }
}

/// brew uninstall and cleanup, and the tap when nothing else installed comes from it.
fn homebrew_uninstall(brew: &std::path::Path) -> Result<(), KeynookError> {
    let run = |arguments: &[&str]| {
        Command::new(brew)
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

/// Deletes what a copy installed by hand on Windows leaves once it has ended: the program
/// set aside under its .old name, its folder when nothing else is in it, and that folder in the
/// person's Path, which the README's install steps add.
pub fn remove_by_hand_after_exit(aside: &std::path::Path) -> Result<(), KeynookError> {
    let aside = powershell_quote(&aside.to_string_lossy());
    after_exit(&format!(
        r#"Remove-Item -LiteralPath {aside} -Force -ErrorAction SilentlyContinue
$folder = Split-Path -Parent {aside}
if (-not (Get-ChildItem -LiteralPath $folder -Force -ErrorAction SilentlyContinue)) {{
  Remove-Item -LiteralPath $folder -Force -ErrorAction SilentlyContinue
  $key = Get-Item -LiteralPath 'HKCU:\Environment'
  $path = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  $kept = ($path -split ';' | Where-Object {{ $_ -and ($_.TrimEnd('\') -ne $folder.TrimEnd('\')) }}) -join ';'
  if ($kept -ne $path) {{ Set-ItemProperty -LiteralPath 'HKCU:\Environment' -Name Path -Value $kept -Type ExpandString }}
}}
"#
    ))
}

/// The PowerShell that removes keynook with Scoop, its cached download, and the bucket when
/// nothing else installed comes from it. Scoop's own buckets stay.
fn scoop_uninstall_script(scoop: &str, bucket: Option<&str>) -> String {
    let quoted = powershell_quote(scoop);
    let mut script = format!("& {quoted} uninstall keynook\n& {quoted} cache rm keynook\n");
    if let Some(bucket) =
        bucket.filter(|b| !["main", "extras", "versions", "nonportable"].contains(b))
    {
        let bucket = powershell_quote(bucket);
        script.push_str(&format!(
            r#"'The bucket keynook came from: ' + {bucket}
$apps = Join-Path (Split-Path -Parent (Split-Path -Parent {quoted})) 'apps'
$others = @(Get-ChildItem -LiteralPath $apps -Directory -ErrorAction SilentlyContinue | Where-Object {{
  $record = Join-Path $_.FullName 'current\install.json'
  (Test-Path -LiteralPath $record) -and ((Get-Content -LiteralPath $record -Raw | ConvertFrom-Json).bucket -eq {bucket})
}})
if ($others.Count -eq 0) {{ & {quoted} bucket rm {bucket} }} else {{ 'Other apps from it: ' + ($others.Name -join ', ') }}
"#
        ));
    } else {
        script
            .push_str("'Scoop recorded no bucket of tyldra''s for keynook, so none is removed.'\n");
    }
    script
}

/// Whether a package other than keynook names Tyldra, from `tool`'s list of name and
/// publisher, one tab-separated pair a line. When the list can't be read, it says yes, so the
/// repository stays.
fn others_installed(tool: &str, arguments: &[&str]) -> bool {
    let Ok(output) = Command::new(tool)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
    else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    lists_others(&String::from_utf8_lossy(&output.stdout))
}

fn lists_others(list: &str) -> bool {
    list.lines().any(|line| {
        let (name, publisher) = line.split_once('\t').unwrap_or((line, ""));
        name != "keynook" && publisher.contains(PUBLISHER)
    })
}

/// The RPM database's entries for signing keys whose owner is Tyldra, as rpm --erase takes them.
fn tyldra_rpm_keys() -> Vec<String> {
    let Ok(output) = Command::new("rpm")
        .args([
            "--query",
            "gpg-pubkey",
            "--queryformat",
            "%{NAME}-%{VERSION}-%{RELEASE}\t%{SUMMARY}\n",
        ])
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(_, owner)| owner.contains(PUBLISHER))
        .map(|(key, _)| key.to_owned())
        .collect()
}

/// dnf, or dnf5 where only that is installed.
fn dnf() -> Result<&'static str, KeynookError> {
    ["/usr/bin/dnf", "/usr/bin/dnf5"]
        .into_iter()
        .find(|tool| std::path::Path::new(tool).exists())
        .map(|tool| tool.rsplit('/').next().unwrap_or(tool))
        .ok_or_else(|| {
            KeynookError::new("DNF isn't installed; remove keynook with your package manager.")
        })
}

/// Runs a command as root: directly when keynook is root, else through sudo, which asks for
/// the password in a terminal and, without one, fails rather than wait.
fn as_root(tool: &str, arguments: &[&str]) -> Result<(), KeynookError> {
    let mut command;
    if is_root() {
        command = Command::new(tool);
    } else {
        command = Command::new("sudo");
        if !terminal::stdin_is_terminal() {
            command.arg("--non-interactive");
        }
        command.arg(tool);
    }
    command.args(arguments);
    let status = command
        .status()
        .map_err(|e| KeynookError::new(format!("Couldn't run {tool}: {e}")))?;
    if status.success() {
        return Ok(());
    }
    Err(KeynookError::with_hint(
        format!(
            "{tool} {} failed (exit {}).",
            arguments.join(" "),
            status.code().unwrap_or(-1)
        ),
        format!("Run it yourself: sudo {tool} {}", arguments.join(" ")),
    ))
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions and can't fail.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(unix))]
fn is_root() -> bool {
    false
}

/// A PowerShell string literal: single quotes, with each one inside doubled.
fn powershell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The script `after_exit` runs: wait for this keynook to end, then the steps. Started
/// through Scoop's shim, keynook's parent is that shim, a keynook.exe that waits for it and
/// holds its own file open a moment longer, so the script waits for it too. Everything it does
/// goes to %TEMP%\keynook-after-exit.log, the one place to see why a step failed, since
/// nothing shows on screen.
fn waiting_script(pid: u32, steps: &str) -> String {
    format!(
        r#"$ErrorActionPreference = 'Continue'
$log = Join-Path $env:TEMP 'keynook-after-exit.log'
& {{
  Get-Date -Format o
  $parent = (Get-CimInstance Win32_Process -Filter "ProcessId = {pid}" -ErrorAction SilentlyContinue).ParentProcessId
  Wait-Process -Id {pid} -ErrorAction SilentlyContinue
  if ($parent) {{
    $shim = Get-Process -Id $parent -ErrorAction SilentlyContinue
    if ($shim -and $shim.ProcessName -eq 'keynook') {{ $shim | Wait-Process -ErrorAction SilentlyContinue }}
  }}
  'keynook {pid} has ended.'
{steps}  'Done.'
}} *>&1 | Out-File -FilePath $log -Encoding utf8
"#
    )
}

/// The PowerShell command that asks WMI to start `script` in a hidden PowerShell. WMI's
/// process is the new one's parent, so it runs outside keynook's process tree and job: Scoop's
/// shim runs keynook in a job that ends every process in it when the shim exits, and the
/// script has to outlive both.
fn launcher(script: &str) -> String {
    // -EncodedCommand takes the script as base64 of UTF-16LE: no quoting reaches the command line.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64_encode(&utf16);
    format!(
        "$startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{{ ShowWindow = [uint16]0 }}; \
         $result = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{{ \
         CommandLine = 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -EncodedCommand {encoded}'; \
         ProcessStartupInformation = $startup }}; exit $result.ReturnValue"
    )
}

#[cfg(windows)]
fn base64_encode(data: &[u8]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, data)
}

#[cfg(not(windows))]
fn base64_encode(data: &[u8]) -> String {
    // Only the tests run this outside Windows; they check the shape, not the encoding.
    format!("<{} bytes>", data.len())
}

/// Starts `steps` in a hidden PowerShell that runs once this keynook has ended.
#[cfg(windows)]
fn after_exit(steps: &str) -> Result<(), KeynookError> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
        ])
        .arg(launcher(&waiting_script(std::process::id(), steps)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| KeynookError::new(format!("Couldn't start PowerShell: {e}")))?;
    if status.success() {
        return Ok(());
    }
    Err(KeynookError::new(format!(
        "Windows didn't start the PowerShell that finishes this (WMI returned {}).",
        status.code().unwrap_or(-1)
    )))
}

#[cfg(not(windows))]
fn after_exit(steps: &str) -> Result<(), KeynookError> {
    let _ = launcher(&waiting_script(std::process::id(), steps));
    Err(KeynookError::new("Scoop and winget run only on Windows."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_strings_keep_their_quotes() {
        assert_eq!(
            powershell_quote(r"C:\Users\O'Neil\scoop"),
            r"'C:\Users\O''Neil\scoop'"
        );
    }

    #[test]
    fn wmi_starts_the_script_hidden_and_reports_how_it_went() {
        let command = launcher("winget uninstall");
        assert!(command.contains("Win32_Process -MethodName Create"));
        assert!(command.contains("ShowWindow = [uint16]0"));
        assert!(command.contains("-WindowStyle Hidden -EncodedCommand "));
        assert!(command.ends_with("exit $result.ReturnValue"));
    }

    #[test]
    fn the_script_waits_for_keynook_first() {
        let script = waiting_script(42, "winget uninstall\n");
        let wait = script.find("Wait-Process -Id 42").unwrap();
        assert!(wait < script.find("winget uninstall").unwrap());
    }

    #[test]
    fn scoop_removes_the_bucket_only_when_it_is_ours() {
        let ours = scoop_uninstall_script("C:/Users/me/scoop/shims/scoop.cmd", Some("tyldra"));
        assert!(ours.contains("& 'C:/Users/me/scoop/shims/scoop.cmd' uninstall keynook"));
        assert!(ours.contains("cache rm keynook"));
        assert!(ours.contains("bucket rm 'tyldra'"));
        assert!(ours.contains(".bucket -eq 'tyldra'"));
        for bucket in [None, Some("main"), Some("extras")] {
            let script = scoop_uninstall_script("C:/scoop/shims/scoop.cmd", bucket);
            assert!(!script.contains("bucket rm"), "{bucket:?}");
        }
    }

    #[test]
    fn the_repository_stays_while_another_tyldra_package_needs_it() {
        assert!(!lists_others(
            "keynook\tTyldra <packages@tyldra.dev>\ncurl\tDebian\n"
        ));
        assert!(lists_others(
            "keynook\tTyldra\nlumen\tTyldra <packages@tyldra.dev>\n"
        ));
        assert!(!lists_others(""));
    }
}
