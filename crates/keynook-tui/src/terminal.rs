//! Puts the view on the terminal: the alternate screen, raw keys, and the terminal back as it
//! was however the view ends.

use std::io::{Write, stdout};
use std::time::Duration;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use crossterm::style::{
    Attribute, Color, Print, SetAttribute, SetBackgroundColor, SetForegroundColor,
};
use crossterm::{cursor, execute, queue, terminal};

use crate::screen::{Host, Screen, Target};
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
    let lines = render(screen, width, height);
    // The selected row gets a soft bar across the screen, so moving with the arrows or the
    // wheel shows at a glance; the › marker still carries it without colour.
    let bar = screen
        .hits
        .iter()
        .find(|hit| hit.target == Target::Row(screen.selected))
        .map(|hit| (hit.y, hit.x.clone()))
        .filter(|_| colour);
    // Hints under the mouse, or lit by the arrows, show as pressed buttons.
    let lit = screen.lit();
    for (row, line) in lines.iter().enumerate() {
        let across = bar
            .as_ref()
            .filter(|(y, _)| *y == row)
            .map(|(_, x)| x.clone());
        queue!(
            out,
            cursor::MoveTo(0, row as u16),
            terminal::Clear(terminal::ClearType::CurrentLine)
        )?;
        let mut used = 0;
        for piece in line {
            let start = used;
            used += piece.text.chars().count();
            if across.as_ref().is_some_and(|x| x.contains(&start)) {
                queue!(out, SetBackgroundColor(Color::DarkGrey))?;
            }
            if lit.iter().any(|(y, x)| *y == row && x.contains(&start)) {
                queue!(out, SetAttribute(Attribute::Reverse))?;
            }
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
        if let Some(x) = across.filter(|x| x.end > used) {
            queue!(
                out,
                SetBackgroundColor(Color::DarkGrey),
                Print(" ".repeat(x.end - used)),
                SetAttribute(Attribute::Reset)
            )?;
        }
    }
    out.flush()
}
