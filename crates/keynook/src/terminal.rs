//! Output and input for a person at a terminal. Data goes to stdout; messages go to stderr so
//! they never mix into `$(keynook get NAME)` or `eval`.

use std::io::{IsTerminal, Write};

#[derive(Debug, Clone, Copy)]
pub enum Style {
    Green,
    Yellow,
    Red,
    Dim,
    Bold,
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Self::Green => "32",
            Self::Yellow => "33",
            Self::Red => "31",
            Self::Dim => "2",
            Self::Bold => "1",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Stream {
    Out,
    Err,
}

pub fn is_terminal(stream: Stream) -> bool {
    match stream {
        Stream::Out => std::io::stdout().is_terminal(),
        Stream::Err => std::io::stderr().is_terminal(),
    }
}

pub fn stdin_is_terminal() -> bool {
    std::io::stdin().is_terminal()
}

fn colours_allowed() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").as_deref() != Ok("dumb")
}

/// `text` in `style` when `stream` is a terminal that takes colour.
pub fn styled(text: &str, style: Style, stream: Stream) -> String {
    if !is_terminal(stream) || !colours_allowed() {
        return text.to_owned();
    }
    format!("\u{1B}[{}m{text}\u{1B}[0m", style.code())
}

/// Styled for stdout, where most data goes.
pub fn out(text: &str, style: Style) -> String {
    styled(text, style, Stream::Out)
}

/// A line for the person running keynook, on stderr.
pub fn say(text: &str) {
    let _ = std::io::stdout().flush();
    let _ = writeln!(std::io::stderr(), "{text}");
}

pub fn warn(text: &str) {
    say(&format!(
        "{} {text}",
        styled("warning:", Style::Yellow, Stream::Err)
    ));
}

pub fn dim(text: &str) {
    say(&styled(text, Style::Dim, Stream::Err));
}

/// Asks a yes-or-no question on the terminal; anything but yes is no.
pub fn confirm(question: &str) -> bool {
    let _ = write!(std::io::stderr(), "{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Reads a line from the terminal without echoing it.
pub fn read_hidden(prompt: &str) -> Option<String> {
    rpassword::prompt_password(prompt).ok()
}
