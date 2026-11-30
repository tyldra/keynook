//! Copies a value to the clipboard, marked so clipboard managers leave it out of their
//! history, and clears it again after a while unless something else was copied since.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

use keynook_core::{KeynookError, SecretValue};
use sha2::{Digest, Sha256};

/// Hands the value to a helper process on stdin, never in its arguments. The helper puts it on
/// the clipboard, which on Linux only lasts while a program serves it, then waits `seconds` and
/// clears it if it's still there. 0 leaves it.
pub fn copy(executable: &str, value: &SecretValue, seconds: u64) -> Result<(), KeynookError> {
    let mut child = Command::new(executable)
        .args(["__clipboard", "--after", &seconds.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| KeynookError::new(format!("Couldn't copy: {error}")))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| KeynookError::new("Couldn't copy."))?;
    stdin
        .write_all(value.exposed().as_bytes())
        .map_err(|error| KeynookError::new(format!("Couldn't copy: {error}")))?;
    drop(stdin);
    // The helper says "ok" on stderr once the clipboard holds the value; then it carries on alone.
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| KeynookError::new("Couldn't copy."))?;
    let mut answer = [0u8; 2];
    match stderr.read_exact(&mut answer) {
        Ok(()) if &answer == b"ok" => Ok(()),
        _ => Err(KeynookError::new(
            "Couldn't put the value on the clipboard.",
        )),
    }
}

fn digest(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

/// The helper: reads the value from stdin, copies it, says ok, waits, and clears.
pub fn hold(after: u64) -> Result<(), KeynookError> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| KeynookError::new(error.to_string()))?;
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| KeynookError::new(format!("No clipboard: {error}")))?;
    set_concealed(&mut clipboard, &text)?;
    let expected = digest(&text);
    drop(text);
    let _ = std::io::stderr().write_all(b"ok");
    let _ = std::io::stderr().flush();
    // Closing the terminal shouldn't leave the value on the clipboard.
    #[cfg(unix)]
    ignore_hangup();
    if after == 0 {
        // On Linux the value lasts only while this process serves it, until something else is copied.
        #[cfg(target_os = "linux")]
        wait_until_replaced(&mut clipboard, &expected);
        return Ok(());
    }
    std::thread::sleep(Duration::from_secs(after));
    if clipboard
        .get_text()
        .is_ok_and(|current| digest(&current) == expected)
    {
        let _ = clipboard.clear();
    }
    Ok(())
}

fn set_concealed(clipboard: &mut arboard::Clipboard, text: &str) -> Result<(), KeynookError> {
    let set = clipboard.set();
    #[cfg(target_os = "macos")]
    let set = {
        use arboard::SetExtApple;
        set.exclude_from_history()
    };
    #[cfg(windows)]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_history().exclude_from_cloud()
    };
    #[cfg(target_os = "linux")]
    let set = {
        use arboard::SetExtLinux;
        set.exclude_from_history()
    };
    set.text(text.to_owned())
        .map_err(|error| KeynookError::new(format!("Couldn't copy: {error}")))
}

#[cfg(target_os = "linux")]
fn wait_until_replaced(clipboard: &mut arboard::Clipboard, expected: &[u8]) {
    while clipboard
        .get_text()
        .is_ok_and(|current| digest(&current) == expected)
    {
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn ignore_hangup() {
    // SAFETY: SIG_IGN is a valid disposition, and nothing else in this process handles SIGHUP.
    unsafe { libc::signal(libc::SIGHUP, libc::SIG_IGN) };
}
