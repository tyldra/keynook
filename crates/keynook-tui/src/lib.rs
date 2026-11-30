//! Keynook's full-screen key manager: the same screen, keys and mouse on macOS, Linux and
//! Windows.

pub mod drawing;
pub mod key;
pub mod list_items;
pub mod palette;
pub mod panel;
pub mod profiles_page;
pub mod rows;
pub mod screen;
pub mod settings;
pub mod style;
pub mod terminal;
pub mod text_input;

use std::time::Duration;

pub use list_items::{ProfileReach, ProfileSource, ProfileView};
pub use palette::{Palette, Tones};
pub use panel::{Frame, Pointer};
pub use screen::{KeynookScreen, ScreenServices};
pub use settings::{FoundKeys, SettingsAccess, SettingsChange, SettingsState, UiExit};
pub use terminal::is_available;

/// Runs the full-screen key manager until the person quits. `announcement` shows until the
/// first key, such as a newer version being out. With `offer_setup`, the setup dialog opens
/// first; else, with `offer_update`, the dialog that offers that newer version. Returns why
/// the screen closed.
pub fn run(
    services: ScreenServices,
    announcement: Option<&str>,
    offer_setup: bool,
    offer_update: Option<&str>,
) -> std::io::Result<UiExit> {
    let mut terminal = terminal::TerminalSession::open()?;
    let variable = |name: &str| std::env::var(name).ok();
    let colors = variable("NO_COLOR").is_none() && variable("TERM").as_deref() != Some("dumb");
    let mut palette = if colors {
        Palette::basic()
    } else {
        Palette::plain()
    };
    let accent = services
        .settings
        .as_ref()
        .map(|s| (s.load)().accent)
        .unwrap_or_default();
    if colors && let Some((text, background)) = terminal.reported_colors(Duration::from_millis(200))
    {
        let true_color = matches!(
            variable("COLORTERM").as_deref(),
            Some("truecolor" | "24bit")
        ) || cfg!(windows) && variable("WT_SESSION").is_some();
        palette.tones = Some(Tones::new(text, background, true_color, palette.accent));
    }
    let mut screen = KeynookScreen::new(services);
    screen.draws_surfaces = palette.tones.is_some();
    screen.accent = accent;
    screen.reload(None);
    if let Some(announcement) = announcement {
        screen.announce(announcement);
    }
    if offer_setup {
        screen.offer_setup();
    } else if let Some(version) = offer_update {
        screen.offer_update(version);
    }
    let mut shown = String::new();
    let mut pointer = Pointer::Default;
    loop {
        let (width, height) = terminal.size();
        screen.prepare(height);
        if colors && palette.accent != screen.accent {
            palette = palette.with_accent(screen.accent);
        }
        let frame = screen.frame(width, height);
        let text = render(&frame, &palette, width);
        if text != shown {
            terminal.write(&text);
            shown = text;
        }
        // A hand over what can be clicked, in terminals that let a program choose (OSC 22).
        if frame.pointer != pointer {
            pointer = frame.pointer;
            terminal.write(&format!("\x1b]22;{}\x1b\\", pointer.raw()));
        }
        // A short wait, so a resize or an expiring notice redraws without a key press.
        for key in terminal.read(Duration::from_millis(250))? {
            if !screen.respond(key, &frame) {
                terminal.close();
                return Ok(std::mem::take(&mut screen.exit));
            }
        }
    }
}

/// One frame: home the cursor, draw every line, clear what's left, then put the cursor in the
/// field being typed in, or hide it on the selection. Synchronized output keeps terminals that
/// support it from showing a half-drawn frame. A line as wide as the window isn't followed by
/// the clear, which would erase its last cell: with wrapping off, the cursor stays on it.
pub fn render(frame: &Frame, palette: &Palette, width: usize) -> String {
    let mut text = String::from("\x1b[?2026h\x1b[H");
    let lines: Vec<String> = frame
        .lines
        .iter()
        .map(|line| {
            let clear = if line.width() < width { "\x1b[K" } else { "" };
            format!("{}{clear}", line.ansi(palette))
        })
        .collect();
    text.push_str(&lines.join("\r\n"));
    text.push_str("\x1b[J");
    match frame.caret {
        Some(caret) => {
            text.push_str(&format!("\x1b[{};{}H", caret.row + 1, caret.column + 1));
            text.push_str(if caret.is_visible {
                "\x1b[?25h"
            } else {
                "\x1b[?25l"
            });
        }
        None => text.push_str("\x1b[?25l"),
    }
    text.push_str("\x1b[?2026l");
    text
}
