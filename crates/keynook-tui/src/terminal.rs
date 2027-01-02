//! Puts the view on the terminal: the alternate screen, raw keys, and the terminal back as it
//! was however the view ends.

use std::io::{Write, stdout};
use std::time::Duration;

use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use crossterm::style::{
    Attribute, Color, Print, SetAttribute, SetBackgroundColor, SetForegroundColor,
};
use crossterm::{cursor, execute, queue, terminal};

use crate::screen::{Host, Mode, Screen};
use crate::view::{Tone, render};

/// Restores the terminal when dropped, panics included.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        if cfg!(unix) {
            let _ = execute!(stdout(), DisableBracketedPaste);
        }
        let _ = execute!(stdout(), terminal::LeaveAlternateScreen, cursor::Show);
    }
}

fn colours() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::env::var("TERM").as_deref() != Ok("dumb")
}

/// Runs the view until the person quits.
pub fn run(host: &dyn Host) -> std::io::Result<()> {
    let mut screen = Screen::new(host);
    terminal::enable_raw_mode()?;
    let _restore = Restore;
    execute!(stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
    // Crossterm reads no paste markers on Windows; there a paste still arrives as typed keys.
    if cfg!(unix) {
        let _ = execute!(stdout(), EnableBracketedPaste);
    }
    let colour = colours();
    loop {
        let (width, height) = terminal::size()?;
        draw(&mut screen, width as usize, height as usize, colour)?;
        if screen.quit {
            return Ok(());
        }
        // A shaking panel moves one step every frame, and an update's bar follows it; otherwise
        // wait for a key.
        let wait = if screen.shake > 0 {
            Duration::from_millis(35)
        } else if matches!(screen.mode, Mode::Updating(..)) {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(30)
        };
        if !event::poll(wait)? {
            if screen.shake > 0 {
                screen.shake -= 1;
            } else {
                screen.idle(host);
            }
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => screen.handle(key, host),
            Event::Paste(pasted) => screen.paste(&pasted, host),
            _ => {}
        }
    }
}

fn draw(screen: &mut Screen, width: usize, height: usize, colour: bool) -> std::io::Result<()> {
    let mut out = stdout();
    queue!(out, cursor::MoveTo(0, 0))?;
    let lines = render(screen, width, height);
    for (row, line) in lines.iter().enumerate() {
        queue!(
            out,
            cursor::MoveTo(0, row as u16),
            terminal::Clear(terminal::ClearType::CurrentLine)
        )?;
        for piece in line {
            if colour {
                match piece.tone {
                    Tone::Plain => {}
                    Tone::Dim => queue!(out, SetAttribute(Attribute::Dim))?,
                    Tone::Strong => queue!(out, SetAttribute(Attribute::Bold))?,
                    Tone::Accent => queue!(out, SetForegroundColor(Color::Cyan))?,
                    Tone::Good => queue!(out, SetForegroundColor(Color::Green))?,
                    Tone::Warn => queue!(out, SetForegroundColor(Color::Yellow))?,
                    Tone::Error => queue!(out, SetForegroundColor(Color::Red))?,
                    Tone::Chip => queue!(
                        out,
                        SetBackgroundColor(Color::Magenta),
                        SetForegroundColor(Color::Black)
                    )?,
                    Tone::Selected => queue!(
                        out,
                        SetAttribute(Attribute::Bold),
                        SetForegroundColor(Color::Cyan)
                    )?,
                    Tone::Danger => queue!(
                        out,
                        SetAttribute(Attribute::Bold),
                        SetForegroundColor(Color::Red)
                    )?,
                }
            } else {
                // Without colour, weight and reverse still mark them.
                match piece.tone {
                    Tone::Strong | Tone::Selected | Tone::Danger => {
                        queue!(out, SetAttribute(Attribute::Bold))?
                    }
                    Tone::Chip => queue!(out, SetAttribute(Attribute::Reverse))?,
                    _ => {}
                }
            }
            queue!(out, Print(&piece.text), SetAttribute(Attribute::Reset))?;
        }
    }
    out.flush()
}
