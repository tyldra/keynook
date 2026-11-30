/// A key press, a paste or a mouse event, read from the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Character(char),
    /// Text pasted in one go; terminals mark it with bracketed paste.
    Paste(String),
    Enter,
    Escape,
    Backspace,
    Delete,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    /// Option-left and option-right: one word at a time.
    WordLeft,
    WordRight,
    /// Option-backspace: the word before the caret.
    DeleteWord,
    Home,
    End,
    PageUp,
    PageDown,
    /// Control plus a letter, such as Control('c').
    Control(char),
    /// Option (or Alt) plus a character the screen has no use for.
    Alt(char),
    Mouse(Mouse),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    /// The pointer moved, with or without a button held.
    Move,
    WheelUp,
    WheelDown,
}

/// A mouse event at a cell, counted from 0 at the top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub action: MouseAction,
    /// 0 is the main button, 2 the right one.
    pub button: u8,
    pub column: usize,
    pub row: usize,
}

impl Mouse {
    pub fn new(action: MouseAction, button: u8, column: usize, row: usize) -> Self {
        Self {
            action,
            button,
            column,
            row,
        }
    }
}

/// A terminal event as a key, or none for events the screen ignores.
pub fn from_event(event: crossterm::event::Event) -> Option<Key> {
    use crossterm::event::{
        Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    };
    match event {
        Event::Paste(text) => Some(Key::Paste(text)),
        Event::Key(key) if key.kind != KeyEventKind::Release => {
            let control = key.modifiers.contains(KeyModifiers::CONTROL);
            let alt = key.modifiers.contains(KeyModifiers::ALT);
            Some(match key.code {
                KeyCode::Enter => Key::Enter,
                KeyCode::Esc => Key::Escape,
                KeyCode::Backspace if alt || control => Key::DeleteWord,
                KeyCode::Backspace => Key::Backspace,
                KeyCode::Delete => Key::Delete,
                KeyCode::Tab => Key::Tab,
                KeyCode::BackTab => Key::BackTab,
                KeyCode::Up => Key::Up,
                KeyCode::Down => Key::Down,
                KeyCode::Left if alt || control => Key::WordLeft,
                KeyCode::Right if alt || control => Key::WordRight,
                KeyCode::Left => Key::Left,
                KeyCode::Right => Key::Right,
                KeyCode::Home => Key::Home,
                KeyCode::End => Key::End,
                KeyCode::PageUp => Key::PageUp,
                KeyCode::PageDown => Key::PageDown,
                KeyCode::Char(c) if control => Key::Control(c.to_ascii_lowercase()),
                KeyCode::Char('b') if alt => Key::WordLeft,
                KeyCode::Char('f') if alt => Key::WordRight,
                KeyCode::Char(c) if alt => Key::Alt(c),
                KeyCode::Char(c) => Key::Character(c),
                _ => return None,
            })
        }
        Event::Mouse(mouse) => {
            let (action, button) = match mouse.kind {
                MouseEventKind::Down(button) => (MouseAction::Press, button_number(button)),
                MouseEventKind::Up(button) => (MouseAction::Release, button_number(button)),
                MouseEventKind::Drag(button) => (MouseAction::Move, button_number(button)),
                MouseEventKind::Moved => (MouseAction::Move, 3),
                MouseEventKind::ScrollUp => (MouseAction::WheelUp, 0),
                MouseEventKind::ScrollDown => (MouseAction::WheelDown, 0),
                _ => return None,
            };
            fn button_number(button: MouseButton) -> u8 {
                match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                }
            }
            Some(Key::Mouse(Mouse::new(
                action,
                button,
                usize::from(mouse.column),
                usize::from(mouse.row),
            )))
        }
        _ => None,
    }
}

/// The keys the hints name, in the words this system's keyboards print on them: control and
/// option on a Mac, Ctrl and Alt elsewhere.
pub mod labels {
    #[cfg(target_os = "macos")]
    mod words {
        pub const COMMANDS: &str = "control k";
        pub const ADD: &str = "control s";
        pub const START_END: &str = "control a  control e";
        pub const DELETE_TO_START: &str = "control u";
        pub const WORD: &str = "option ← →";
        pub const DELETE_WORD: &str = "control w  option delete";
    }
    #[cfg(not(target_os = "macos"))]
    mod words {
        pub const COMMANDS: &str = "ctrl k";
        pub const ADD: &str = "ctrl s";
        pub const START_END: &str = "ctrl a  ctrl e";
        pub const DELETE_TO_START: &str = "ctrl u";
        pub const WORD: &str = "alt ← →";
        pub const DELETE_WORD: &str = "ctrl w  alt backspace";
    }
    pub use words::*;
}
