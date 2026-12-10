//! Keynook's full-screen view: the project here and every key, in one quiet list.
//!
//! `Screen` holds the state and answers keys; `view` turns it into lines; `run` puts them
//! on the terminal. Tests drive `Screen` and read the lines without a terminal.

mod screen;
mod terminal;
mod view;

pub use screen::{Host, Mode, Page, Place, Prompt, Row, SHAKE_FRAMES, Screen};
pub use terminal::run;
pub use view::{Line, Span, Tone, render, text};
