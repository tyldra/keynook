//! The terminal in raw mode on the alternate screen: keys arrive one at a time without echo,
//! the person's scrollback stays untouched, and everything is put back on the way out.

use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use crossterm::{cursor, event, execute, terminal};

use crate::key::{self, Key};
use crate::palette::Rgb;

/// What leaving writes, in a form a signal handler can write as it is.
#[cfg(unix)]
const LEAVE: &[u8] = b"\x1b]22;default\x1b\\\x1b[?1006l\x1b[?1015l\x1b[?1003l\x1b[?1002l\x1b[?1000l\x1b[?7h\x1b[?2004l\x1b[?25h\x1b[?1049l";

pub struct TerminalSession {
    is_open: bool,
}

impl TerminalSession {
    /// Opens the screen. Fails when standard input or output isn't a terminal.
    pub fn open() -> io::Result<Self> {
        if !is_available() {
            return Err(io::Error::other(
                "Standard input and output must be a terminal.",
            ));
        }
        #[cfg(unix)]
        signals::save_and_install()?;
        terminal::enable_raw_mode()?;
        // The alternate screen, no cursor, bracketed paste, no line wrap, and clicks, the
        // scroll wheel and the pointer's movement reported as mouse events.
        execute!(
            io::stdout(),
            terminal::EnterAlternateScreen,
            cursor::Hide,
            event::EnableBracketedPaste,
            terminal::DisableLineWrap,
            event::EnableMouseCapture
        )?;
        Ok(Self { is_open: true })
    }

    pub fn close(&mut self) {
        if !std::mem::take(&mut self.is_open) {
            return;
        }
        let mut out = io::stdout();
        let _ = out.write_all(b"\x1b]22;default\x1b\\");
        let _ = execute!(
            out,
            event::DisableMouseCapture,
            terminal::EnableLineWrap,
            event::DisableBracketedPaste,
            cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
        #[cfg(unix)]
        signals::restore_defaults();
    }

    /// Columns and rows, with a fallback when the terminal doesn't say.
    pub fn size(&self) -> (usize, usize) {
        match terminal::size() {
            Ok((width, height)) if width > 0 && height > 0 => (width as usize, height as usize),
            _ => (80, 24),
        }
    }

    /// Waits up to `wait` for input and returns every key that arrived; empty when nothing did
    /// or the window only changed size.
    pub fn read(&self, wait: Duration) -> io::Result<Vec<Key>> {
        let mut keys = Vec::new();
        if !event::poll(wait)? {
            return Ok(keys);
        }
        loop {
            if let Some(key) = key::from_event(event::read()?) {
                keys.push(key);
            }
            if !event::poll(Duration::ZERO)? {
                return Ok(keys);
            }
        }
    }

    /// The text and background colours the terminal reports, or none when it doesn't answer
    /// within `wait`. Keys typed while it waits are dropped.
    pub fn reported_colors(&self, wait: Duration) -> Option<(Rgb, Rgb)> {
        #[cfg(unix)]
        {
            self.write(crate::palette::color_report::REQUEST);
            let deadline = Instant::now() + wait;
            let mut received = Vec::new();
            while !crate::palette::color_report::is_complete(&received) {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                match signals::read_waiting(left) {
                    Some(bytes) => received.extend(bytes),
                    None => break,
                }
            }
            crate::palette::color_report::parse(&received)
        }
        #[cfg(windows)]
        {
            // Windows Terminal draws Campbell unless the person chose another scheme; the
            // console host doesn't answer colour queries at all.
            let _ = (wait, Instant::now());
            std::env::var_os("WT_SESSION").map(|_| (Rgb::hex(0xCCCCCC), Rgb::hex(0x0C0C0C)))
        }
    }

    pub fn write(&self, text: &str) {
        let mut out = io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether this process can open the screen: both ends are a terminal.
pub fn is_available() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod signals {
    use std::io;
    use std::sync::OnceLock;
    use std::time::Duration;

    /// The terminal settings to put back when a signal ends the screen early. Set once before
    /// the screen opens; read only by the signal handler.
    static SAVED: OnceLock<libc::termios> = OnceLock::new();
    const SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

    extern "C" fn leave(number: libc::c_int) {
        // SAFETY: only async-signal-safe calls: write and tcsetattr on a constant buffer and
        // settings stored before the handler was installed, then _exit.
        unsafe {
            libc::write(
                libc::STDOUT_FILENO,
                super::LEAVE.as_ptr().cast(),
                super::LEAVE.len(),
            );
            if let Some(saved) = SAVED.get() {
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSAFLUSH, saved);
            }
            libc::_exit(128 + number);
        }
    }

    pub fn save_and_install() -> io::Result<()> {
        if SAVED.get().is_none() {
            // SAFETY: termios is plain data; tcgetattr fills the local value or fails.
            let mut settings: libc::termios = unsafe { std::mem::zeroed() };
            // SAFETY: tcgetattr writes one termios, the local variable.
            if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut settings) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let _ = SAVED.set(settings);
        }
        for signal in SIGNALS {
            // SAFETY: installs a handler that only makes async-signal-safe calls.
            unsafe {
                libc::signal(
                    signal,
                    leave as extern "C" fn(libc::c_int) as libc::sighandler_t,
                );
            }
        }
        Ok(())
    }

    pub fn restore_defaults() {
        for signal in SIGNALS {
            // SAFETY: puts back the default action for a signal this module changed.
            unsafe {
                libc::signal(signal, libc::SIG_DFL);
            }
        }
    }

    /// Waits up to `wait` for bytes on standard input; none when nothing arrived.
    pub fn read_waiting(wait: Duration) -> Option<Vec<u8>> {
        let mut descriptor = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        let milliseconds = wait.as_millis().clamp(1, i32::MAX as u128) as libc::c_int;
        // SAFETY: poll reads one pollfd, the local variable.
        if unsafe { libc::poll(&mut descriptor, 1, milliseconds) } <= 0 {
            return None;
        }
        let mut buffer = [0u8; 1024];
        // SAFETY: read writes at most buffer.len() bytes into the local array.
        let count =
            unsafe { libc::read(libc::STDIN_FILENO, buffer.as_mut_ptr().cast(), buffer.len()) };
        if count <= 0 {
            return None;
        }
        Some(buffer[..count as usize].to_vec())
    }
}
