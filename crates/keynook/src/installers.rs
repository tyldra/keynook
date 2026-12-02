//! Updating and removing keynook through the package manager that installed it, so the
//! manager's own records stay true: a removed program it still lists, or a new version it
//! didn't install, breaks its next install or upgrade.
//!
//! Windows can't replace or delete a running program, so Scoop runs once this keynook has
//! ended, from a hidden PowerShell that waits for it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use keynook_core::KeynookError;
use keynook_core::updates::{Installation, SYSTEM_PROGRAM};

use crate::terminal;
use crate::updates::{output, run};

/// Where Homebrew and Scoop get keynook, as they name it and as GitHub serves it.
pub const TAP: &str = "tyldra/tools";
pub const FORMULA: &str =
    "https://raw.githubusercontent.com/tyldra/homebrew-tools/main/Formula/keynook.rb";
pub const MANIFEST: &str =
    "https://raw.githubusercontent.com/tyldra/scoop-bucket/main/bucket/keynook.json";
/// The site the APT and DNF repositories are served from.
const PACKAGES_SITE: &str = "tyldra.github.io/packages";
/// What the install steps in the README add for APT.
const APT_SOURCE: &str = "/etc/apt/sources.list.d/tyldra.sources";
const APT_KEY: &str = "/etc/apt/keyrings/tyldra.asc";
/// What they add for DNF.
const DNF_REPO: &str = "/etc/yum.repos.d/tyldra.repo";
/// What they add for APK: a line in the first, and a key.
const APK_REPOSITORIES: &str = "/etc/apk/repositories";
const APK_KEY: &str = "/etc/apk/keys/tyldra.rsa.pub";
/// What they add for pacman: a [tyldra] section, and a key with this fingerprint.
const PACMAN_CONF: &str = "/etc/pacman.conf";
const SIGNING_KEY: &str = "F550290DB0509814E00CA76DA6A710A98814BB40";
/// Every Tyldra package names Tyldra as its maintainer (Debian, Alpine), vendor (RPM) or
/// packager (Arch); the repository goes only once none is left.
const PUBLISHER: &str = "Tyldra";

/// How an update or an uninstall went.
#[derive(Debug, PartialEq, Eq)]
pub enum Done {
    /// Finished.
    Now,
    /// Runs once this keynook has ended.
    WhenKeynookEnds,
}

/// Updates keynook with its package manager, as a person asked with keynook update.
pub fn update(installation: &Installation) -> Result<Done, KeynookError> {
    match installation {
        Installation::Homebrew { brew } => {
            // brew upgrade only sees a new version once the tap is up to date.
            run(brew, &["update", "--quiet"], false)?;
            run(brew, &["upgrade", "--formula", "keynook"], false)?;
            Ok(Done::Now)
        }
        Installation::Scoop { scoop, .. } => {
            let scoop = powershell_quote(&scoop.to_string_lossy());
            // scoop update first fetches the buckets, so it sees the new version.
            after_exit(&format!("& {scoop} update\n& {scoop} update keynook\n"))?;
            Ok(Done::WhenKeynookEnds)
        }
        Installation::Deb => {
            as_root("apt-get", &["update", "--quiet"])?;
            as_root(
                "apt-get",
                &["install", "--only-upgrade", "--yes", "keynook"],
            )?;
            Ok(Done::Now)
        }
        Installation::Rpm => {
            as_root(dnf()?, &["upgrade", "--refresh", "--assumeyes", "keynook"])?;
            Ok(Done::Now)
        }
        Installation::Apk => {
            as_root("apk", &["update", "--quiet"])?;
            as_root("apk", &["upgrade", "keynook"])?;
            Ok(Done::Now)
        }
        // Arch doesn't support updating one package without the rest, so that stays the
        // person's choice.
        Installation::Pacman => Err(KeynookError::with_hint(
            "Arch updates all its packages together, so keynook doesn't update on its own.",
            installation.how_to_update(),
        )),
        Installation::Other(name) => Err(KeynookError::with_hint(
            format!("This keynook was installed with {name}, so keynook doesn't replace it."),
            installation.how_to_update(),
        )),
        Installation::Script(_) | Installation::Manual(_) => Err(KeynookError::new(
            "This copy has no package manager to update it.",
        )),
    }
}

/// Whether a person told Homebrew to keep this version.
pub fn is_pinned(brew: &Path) -> bool {
    brew.parent()
        .and_then(Path::parent)
        .is_some_and(|prefix| prefix.join("var/homebrew/pinned/keynook").exists())
}

/// Updates Homebrew's copy without being asked, when the tap's formula downloads the archive with
/// the signed SHA-256. It leaves Homebrew's cleanup of everything else to the person's own runs.
pub fn update_unasked(brew: &Path, sha256: &str) -> Result<(), KeynookError> {
    run(brew, &["update", "--quiet"], true)?;
    let tap = output(brew, &["--repository", TAP])?;
    let formula = Path::new(tap.lines().next().unwrap_or_default()).join("Formula/keynook.rb");
    let formula = std::fs::read_to_string(formula).map_err(|e| KeynookError::new(e.to_string()))?;
    if !formula.contains(&format!("sha256 \"{}\"", sha256.to_lowercase())) {
        return Err(KeynookError::new(
            "Homebrew's formula isn't for the signed release; nothing was changed.",
        ));
    }
    let status = Command::new(brew)
        .args(["upgrade", "--formula", &format!("{TAP}/keynook")])
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .env("HOMEBREW_CLEANUP_PERIODIC_FULL_DAYS", "36500")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| KeynookError::new(format!("Couldn't run Homebrew: {e}")))?;
    if !status.success() {
        return Err(KeynookError::new("Homebrew couldn't update Keynook."));
    }
    Ok(())
}

/// Where the package manager keeps its newest installed keynook; none when it updates only once
/// this keynook has ended, or isn't one Keynook drives.
pub fn program(installation: &Installation) -> Option<PathBuf> {
    match installation {
        // Homebrew's own link to the version in use, beside the Cellar.
        Installation::Homebrew { brew } => {
            Some(brew.parent()?.parent()?.join("opt/keynook/bin/keynook"))
        }
        Installation::Deb | Installation::Rpm | Installation::Apk | Installation::Pacman => {
            Some(PathBuf::from(SYSTEM_PROGRAM))
        }
        _ => None,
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
        Installation::Scoop { scoop } => {
            after_exit(&scoop_uninstall_script(&scoop.to_string_lossy()))?;
            Ok("Keynook goes with scoop uninstall as soon as this keynook ends.".into())
        }
        Installation::Deb => {
            // Purged, so dpkg keeps no record of it.
            as_root("apt-get", &["purge", "--yes", "keynook"])?;
            if !others_installed(
                "dpkg-query",
                &["--show", "--showformat", "${Package}\t${Maintainer}\n"],
                lists_others,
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
                lists_others,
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
        Installation::Apk => {
            as_root("apk", &["del", "--quiet", "keynook"])?;
            // APK's own list of what is installed: a paragraph per package, P: its name and
            // m: its maintainer.
            if !others_installed("cat", &["/lib/apk/db/installed"], |list| {
                paragraphs_list_others(list, "P:", "m:")
            }) {
                as_root("sh", &["-c", &apk_repository_script()])?;
            }
            Ok("Uninstalled keynook with APK.".into())
        }
        Installation::Pacman => {
            as_root("pacman", &["-Rn", "--noconfirm", "keynook"])?;
            as_root("sh", &["-c", "rm -f /var/cache/pacman/pkg/keynook-[0-9]*"])?;
            if !others_installed("env", &["LC_ALL=C", "pacman", "-Qi"], |list| {
                paragraphs_list_others(list, "Name", "Packager")
            }) {
                as_root("sh", &["-c", &pacman_repository_script()])?;
            }
            Ok("Uninstalled keynook with pacman.".into())
        }
        Installation::Other(name) => Err(KeynookError::with_hint(
            format!("Left the program: it was installed with {name}."),
            format!("Remove it with {name}."),
        )),
        Installation::Script(_) | Installation::Manual(_) => Err(KeynookError::new(
            "This copy has no package manager to remove it.",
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

/// The PowerShell that removes keynook with Scoop, its cached download, and the bucket it came
/// from when nothing else installed comes from it. Scoop's own buckets stay. `scoop export`
/// says which bucket each installed app came from; it runs before the uninstall.
fn scoop_uninstall_script(scoop: &str) -> String {
    let scoop = powershell_quote(scoop);
    format!(
        r#"$installed = @((& {scoop} export | Out-String | ConvertFrom-Json).apps)
$bucket = ($installed | Where-Object {{ $_.Name -eq 'keynook' }} | Select-Object -First 1).Source
'The bucket keynook came from: ' + $bucket
& {scoop} uninstall keynook
& {scoop} cache rm keynook
if ($bucket -and ($bucket -notin 'main', 'extras', 'versions', 'nonportable')) {{
  $others = @($installed | Where-Object {{ $_.Name -ne 'keynook' -and $_.Source -eq $bucket }})
  if ($others.Count -eq 0) {{ & {scoop} bucket rm $bucket }} else {{ 'Other apps from it: ' + ($others.Name -join ', ') }}
}}
"#
    )
}

/// Removes the repository's line, its key and its cached index, which is the one whose
/// description is tyldra.
fn apk_repository_script() -> String {
    format!(
        r#"sed -i '\|^https://{PACKAGES_SITE}/apk/*$|d' {APK_REPOSITORIES}
rm -f {APK_KEY}
for index in /var/cache/apk/APKINDEX.*.tar.gz /etc/apk/cache/APKINDEX.*.tar.gz; do
  if [ "$(tar -xzOf "$index" DESCRIPTION 2>/dev/null)" = tyldra ]; then rm -f "$index"; fi
done
"#
    )
}

/// Removes the [tyldra] section's lines from pacman.conf, which keeps its permissions, the
/// repository's databases and its key.
fn pacman_repository_script() -> String {
    format!(
        r#"set -e
kept=$(mktemp)
awk '/^\[/ {{ ours = ($0 == "[tyldra]") }} !(ours && /^(\[|SigLevel|Server)/)' {PACMAN_CONF} >"$kept"
cat "$kept" >{PACMAN_CONF}
rm -f "$kept" /var/lib/pacman/sync/tyldra.*
if pacman-key --list-keys {SIGNING_KEY} >/dev/null 2>&1; then pacman-key --delete {SIGNING_KEY} >/dev/null 2>&1; fi
"#
    )
}

/// Whether a package other than keynook names Tyldra, as `find` reads it from `tool`'s list.
/// When the list can't be read, it says yes, so the repository stays.
fn others_installed(tool: &str, arguments: &[&str], find: impl Fn(&str) -> bool) -> bool {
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
    find(&String::from_utf8_lossy(&output.stdout))
}

/// From a list of name and publisher, one tab-separated pair a line.
fn lists_others(list: &str) -> bool {
    list.lines().any(|line| {
        let (name, publisher) = line.split_once('\t').unwrap_or((line, ""));
        name != "keynook" && publisher.contains(PUBLISHER)
    })
}

/// From a list with a paragraph per package, where the lines starting with `name` and
/// `publisher` say which and whose.
fn paragraphs_list_others(list: &str, name: &str, publisher: &str) -> bool {
    list.split("\n\n").any(|package| {
        let value = |field: &str| {
            package
                .lines()
                .find_map(|line| line.strip_prefix(field))
                .map(|rest| rest.trim_start_matches([' ', ':']).trim())
        };
        value(name).is_some_and(|name| name != "keynook")
            && value(publisher).is_some_and(|publisher| publisher.contains(PUBLISHER))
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

/// Runs a command as root: directly when keynook is root, else through sudo, or doas where
/// there is no sudo (Alpine), which ask for the password in a terminal and, without one, fail
/// rather than wait.
fn as_root(tool: &str, arguments: &[&str]) -> Result<(), KeynookError> {
    let asker = ["sudo", "doas"]
        .into_iter()
        .find(|asker| on_path(asker))
        .unwrap_or("sudo");
    let mut command;
    if is_root() {
        command = Command::new(tool);
    } else {
        command = Command::new(asker);
        if !terminal::stdin_is_terminal() {
            command.arg("-n");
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
        format!("Run it yourself: {asker} {tool} {}", arguments.join(" ")),
    ))
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|folder| folder.join(tool).is_file()))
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
    Err(KeynookError::new("Scoop runs only on Windows."))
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
        let command = launcher("scoop uninstall");
        assert!(command.contains("Win32_Process -MethodName Create"));
        assert!(command.contains("ShowWindow = [uint16]0"));
        assert!(command.contains("-WindowStyle Hidden -EncodedCommand "));
        assert!(command.ends_with("exit $result.ReturnValue"));
    }

    #[test]
    fn the_script_waits_for_keynook_first() {
        let script = waiting_script(42, "scoop uninstall\n");
        let wait = script.find("Wait-Process -Id 42").unwrap();
        assert!(wait < script.find("scoop uninstall").unwrap());
    }

    #[test]
    fn scoop_reads_the_bucket_before_removing_keynook() {
        let script = scoop_uninstall_script("C:/Users/O'Neil/scoop/shims/scoop.cmd");
        let read = script
            .find("export | Out-String | ConvertFrom-Json")
            .unwrap();
        let uninstall = script
            .find("& 'C:/Users/O''Neil/scoop/shims/scoop.cmd' uninstall keynook")
            .unwrap();
        assert!(read < uninstall);
        assert!(script.contains("cache rm keynook"));
        assert!(script.contains("bucket rm $bucket"));
        assert!(script.contains("-notin 'main', 'extras', 'versions', 'nonportable'"));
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
        let alpine = "C:Q1\nP:musl\nV:1.2\nm:Alpine\n\nC:Q2\nP:keynook\nm:Tyldra <a@b.c>\n";
        assert!(!paragraphs_list_others(alpine, "P:", "m:"));
        let alpine = format!("{alpine}\nC:Q3\nP:lumen\nV:1.0\nm:Tyldra <a@b.c>\n");
        assert!(paragraphs_list_others(&alpine, "P:", "m:"));
        let arch = "Name            : keynook\nPackager        : Tyldra <a@b.c>\n\nName            : bash\nPackager        : Someone\n";
        assert!(!paragraphs_list_others(arch, "Name", "Packager"));
        let arch = format!("{arch}\nName            : lumen\nPackager        : Tyldra <a@b.c>\n");
        assert!(paragraphs_list_others(&arch, "Name", "Packager"));
    }
}
