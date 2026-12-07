//! Puts the view on the terminal: the alternate screen, raw keys, and the terminal back as it
//! was however the view ends.

use std::io::{Write, stdout};
use std::time::Duration;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::style::{Attribute, Color, Print, SetAttribute, SetForegroundColor};
use crossterm::{cursor, execute, queue, terminal};

use crate::screen::{Host, Screen};
use crate::view::{Tone, render};

/// Restores the terminal when dropped, panics included.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(
            stdout(),
            DisableMouseCapture,
            terminal::LeaveAlternateScreen,
            cursor::Show
        );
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
    execute!(
        stdout(),
        terminal::EnterAlternateScreen,
        EnableMouseCapture,
        cursor::Hide
    )?;
    let colour = colours();
    loop {
        let (width, height) = terminal::size()?;
        draw(&mut screen, width as usize, height as usize, colour)?;
        if screen.quit {
            return Ok(());
        }
        if !event::poll(Duration::from_secs(30))? {
            // Refresh the approval's time left.
            screen.reload(host);
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => screen.handle(key, host),
            Event::Mouse(mouse) => screen.mouse(mouse, host),
            _ => {}
        }
    }
}

fn draw(screen: &mut Screen, width: usize, height: usize, colour: bool) -> std::io::Result<()> {
    let mut out = stdout();
    queue!(out, cursor::MoveTo(0, 0))?;
    for (row, line) in render(screen, width, height).iter().enumerate() {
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
                }
            } else if piece.tone == Tone::Strong {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            queue!(out, Print(&piece.text), SetAttribute(Attribute::Reset))?;
        }
    }
    out.flush()
}
