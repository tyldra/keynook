//! The full-screen view, driven by keys and clicks over a vault kept in memory. A port of
//! ScreenTests.swift; the KeyDecoder suite is replaced by tests of crossterm event mapping.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use keynook_core::doctor::{DoctorCheck, Level};
use keynook_core::memory::{MemorySession, MemoryStore};
use keynook_core::preferences::Accent;
use keynook_core::project::Profile;
use keynook_core::registry::Registry;
use keynook_core::{KeyName, KeyScope, KeynookError, SecretValue, Vault};
use keynook_tui::key::{self, Key, Mouse, MouseAction, labels};
use keynook_tui::palette::Rgb;
use keynook_tui::panel::{Caret, Click};
use keynook_tui::style::{Line, Style};
use keynook_tui::text_input::TextInput;
use keynook_tui::{
    FoundKeys, Frame, KeynookScreen, Palette, Pointer, ProfileReach, ProfileSource, ProfileView,
    ScreenServices, SettingsAccess, SettingsChange, SettingsState, Tones, UiExit,
};

fn name(raw: &str) -> KeyName {
    KeyName::new(raw).unwrap()
}

fn secret(raw: &str) -> SecretValue {
    SecretValue::new(raw).unwrap()
}

// MARK: - Key events

fn key_event(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

fn mouse_event(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn reads_arrows_enter_and_text() {
    let none = KeyModifiers::NONE;
    let keys: Vec<Option<Key>> = [
        key_event(KeyCode::Up, none),
        key_event(KeyCode::Down, none),
        key_event(KeyCode::Char('x'), none),
        key_event(KeyCode::Enter, none),
        key_event(KeyCode::Backspace, none),
        key_event(KeyCode::Char('é'), none),
    ]
    .into_iter()
    .map(key::from_event)
    .collect();
    assert_eq!(
        keys,
        [
            Some(Key::Up),
            Some(Key::Down),
            Some(Key::Character('x')),
            Some(Key::Enter),
            Some(Key::Backspace),
            Some(Key::Character('é')),
        ]
    );
}

#[test]
fn escape_and_control_keys() {
    assert_eq!(
        key::from_event(key_event(KeyCode::Esc, KeyModifiers::NONE)),
        Some(Key::Escape)
    );
    assert_eq!(
        key::from_event(key_event(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        Some(Key::Control('c'))
    );
    // A key's release is not a key.
    assert_eq!(
        key::from_event(Event::Key(KeyEvent::new_with_kind(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
            KeyEventKind::Release
        ))),
        None
    );
}

#[test]
fn reads_option_keys_as_word_moves_instead_of_escape() {
    let alt = KeyModifiers::ALT;
    let keys: Vec<Option<Key>> = [
        key_event(KeyCode::Char('b'), alt),
        key_event(KeyCode::Char('f'), alt),
        key_event(KeyCode::Left, alt),
        key_event(KeyCode::Right, alt),
        key_event(KeyCode::Backspace, alt),
        key_event(KeyCode::BackTab, KeyModifiers::SHIFT),
        key_event(KeyCode::Char(']'), alt),
    ]
    .into_iter()
    .map(key::from_event)
    .collect();
    assert_eq!(
        keys,
        [
            Some(Key::WordLeft),
            Some(Key::WordRight),
            Some(Key::WordLeft),
            Some(Key::WordRight),
            Some(Key::DeleteWord),
            Some(Key::BackTab),
            Some(Key::Alt(']')),
        ]
    );
}

#[test]
fn reads_a_bracketed_paste() {
    assert_eq!(
        key::from_event(Event::Paste("sk-abcdef".into())),
        Some(Key::Paste("sk-abcdef".into()))
    );
}

#[test]
fn reads_clicks_the_pointers_movement_and_the_scroll_wheel() {
    let keys: Vec<Option<Key>> = [
        mouse_event(MouseEventKind::Down(MouseButton::Left), 4, 2),
        mouse_event(MouseEventKind::Up(MouseButton::Left), 4, 2),
        mouse_event(MouseEventKind::Moved, 7, 3),
        mouse_event(MouseEventKind::Drag(MouseButton::Left), 8, 3),
        mouse_event(MouseEventKind::Down(MouseButton::Right), 8, 3),
        mouse_event(MouseEventKind::ScrollUp, 0, 0),
        mouse_event(MouseEventKind::ScrollDown, 0, 0),
    ]
    .into_iter()
    .map(key::from_event)
    .collect();
    let mouse =
        |action, button, column, row| Some(Key::Mouse(Mouse::new(action, button, column, row)));
    assert_eq!(
        keys,
        [
            mouse(MouseAction::Press, 0, 4, 2),
            mouse(MouseAction::Release, 0, 4, 2),
            mouse(MouseAction::Move, 3, 7, 3),
            mouse(MouseAction::Move, 0, 8, 3),
            mouse(MouseAction::Press, 2, 8, 3),
            mouse(MouseAction::WheelUp, 0, 0, 0),
            mouse(MouseAction::WheelDown, 0, 0, 0),
        ]
    );
}

// MARK: - TextInput

#[test]
fn edits_at_the_caret() {
    let mut input = TextInput::new("OPENAI_KEY");
    fn apply(input: &mut TextInput, keys: &[Key]) -> bool {
        keys.iter().all(|key| input.apply(key, true))
    }
    let moved = apply(&mut input, &[Key::WordLeft]);
    input.insert("API_");
    assert!(moved && input.text() == "OPENAI_API_KEY");
    let deleted = apply(&mut input, &[Key::Home, Key::Delete]);
    assert!(deleted && input.text() == "PENAI_API_KEY");
    let deleted_word = apply(&mut input, &[Key::End, Key::Control('w')]);
    assert!(deleted_word && input.text() == "PENAI_API_");
    let cleared_after = apply(&mut input, &[Key::WordLeft, Key::Control('k')]);
    assert!(cleared_after && input.text() == "PENAI_");
    let cleared = apply(&mut input, &[Key::Control('u')]);
    assert!(cleared && input.is_empty());
    let up = apply(&mut input, &[Key::Up]);
    assert!(!up);
}

#[test]
fn a_hidden_value_keeps_its_caret_at_the_end() {
    let mut input = TextInput::new("secret");
    let handled = input.apply(&Key::Left, false);
    input.insert("!");
    assert!(handled);
    assert_eq!(input.text(), "secret!");
}

#[test]
fn shows_the_end_of_text_longer_than_the_field() {
    let input = TextInput::new("ABCDEFGHIJ");
    let (text, caret) = input.visible(5);
    assert_eq!(text, "GHIJ");
    assert_eq!(caret, 4);
}

// MARK: - The screen

/// The test vault, the names the screen asked to copy and a clock the tests move by hand.
struct Fixture {
    _directory: tempfile::TempDir,
    vault: Vault,
    session: Arc<MemorySession>,
    copied: Rc<RefCell<Vec<String>>>,
    clock: Rc<Cell<f64>>,
}

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let session = Arc::new(MemorySession::default());
    let vault = Vault::new(
        Registry::new(directory.path().join("keys")),
        Arc::new(MemoryStore::default()),
        Some(session.clone()),
    );
    Fixture {
        _directory: directory,
        vault,
        session,
        copied: Rc::new(RefCell::new(Vec::new())),
        clock: Rc::new(Cell::new(1_000_000.0)),
    }
}

/// Settings over a state kept in memory; turning automatic updates on fails, as a stand-in for
/// any change that can't be made.
#[derive(Clone)]
struct SavedSettings {
    state: Rc<RefCell<SettingsState>>,
    changes: Rc<RefCell<Vec<SettingsChange>>>,
    exported: Rc<RefCell<Vec<String>>>,
    /// What checking for updates finds.
    available: Rc<RefCell<Option<String>>>,
}

impl SavedSettings {
    fn new() -> Self {
        let mut state = SettingsState::new("0.3.2");
        state.terminals = false;
        state.open_at_login = false;
        state.automatic_updates = false;
        state.clipboard_seconds = 45;
        state.shell_ready = false;
        state.newer_version = Some("0.3.3".into());
        state.key_count = 2;
        Self {
            state: Rc::new(RefCell::new(state)),
            changes: Rc::default(),
            exported: Rc::default(),
            available: Rc::default(),
        }
    }
}

/// The switches the profile dialog asks for.
#[derive(Clone, Default)]
struct Switches {
    made: Rc<RefCell<Vec<String>>>,
}

fn demo_shop() -> ProfileView {
    ProfileView {
        profile: Some(Profile::dev()),
        source: Some(ProfileSource::Folder),
        project: Some("demo-shop".into()),
        profiles: vec![Profile::dev(), Profile::prod()],
        uses: BTreeSet::from([name("DATABASE_URL")]),
    }
}

impl Fixture {
    fn screen(&self) -> KeynookScreen {
        self.screen_with_file(Some(""))
    }

    /// A screen over the test vault. Copying a key whose name starts with FAIL fails, and a
    /// missing file can't be read.
    fn screen_with_file(&self, file: Option<&str>) -> KeynookScreen {
        let copied = self.copied.clone();
        let clock = self.clock.clone();
        let file = file.map(str::to_owned);
        let mut services = ScreenServices::new(
            self.vault.clone(),
            move |name, _| {
                if name.as_str().starts_with("FAIL") {
                    return Err(KeynookError::new("The clipboard is busy."));
                }
                copied.borrow_mut().push(name.as_str().to_owned());
                Ok(())
            },
            || {
                vec![DoctorCheck::new(
                    "Keychain",
                    Level::Ok,
                    "Every key has a value.",
                )]
            },
            move |path| match &file {
                Some(file) => Ok(file.clone()),
                None => Err(KeynookError::new(format!("Couldn't read {path}."))),
            },
        );
        services.now = Box::new(move || clock.get());
        services.store_name = "Keychain".into();
        let mut screen = KeynookScreen::new(services);
        screen.reload(None);
        screen
    }

    fn settings_screen(&self, saved: &SavedSettings) -> KeynookScreen {
        let mut services = ScreenServices::new(
            self.vault.clone(),
            |_, _| Ok(()),
            Vec::new,
            |_| Ok(String::new()),
        );
        let (load, apply, available, exported) =
            (saved.clone(), saved.clone(), saved.clone(), saved.clone());
        services.settings = Some(SettingsAccess {
            load: Box::new(move || load.state.borrow().clone()),
            apply: Box::new(move |change| {
                apply.changes.borrow_mut().push(change.clone());
                let mut state = apply.state.borrow_mut();
                match change {
                    SettingsChange::Terminals(on) => state.terminals = on,
                    SettingsChange::OpenAtLogin(on) => state.open_at_login = on,
                    SettingsChange::AutomaticUpdates(on) => {
                        if on {
                            return Err(KeynookError::new("Updates are off for this test."));
                        }
                    }
                    SettingsChange::ClipboardSeconds(seconds) => state.clipboard_seconds = seconds,
                    SettingsChange::Accent(accent) => state.accent = accent,
                    SettingsChange::Profile(profile) => state.profile = profile,
                    SettingsChange::SetupOffered | SettingsChange::UpdateOffered(_) => {}
                }
                Ok(())
            }),
            check_for_update: Some(Box::new(move || Ok(available.available.borrow().clone()))),
        });
        services.export = Some(Box::new(move |path| {
            exported.exported.borrow_mut().push(path.to_owned());
            Ok(2)
        }));
        services.store_name = "Keychain".into();
        let mut screen = KeynookScreen::new(services);
        screen.reload(None);
        screen
    }

    /// A screen in a project, recording the switches the profile dialog asks for.
    fn profile_screen(&self, profile: ProfileView, switches: &Switches) -> KeynookScreen {
        let copied = self.copied.clone();
        let mut services = ScreenServices::new(
            self.vault.clone(),
            move |name, _| {
                copied.borrow_mut().push(name.as_str().to_owned());
                Ok(())
            },
            Vec::new,
            |_| Ok(String::new()),
        );
        services.profile = Box::new(move || profile.clone());
        let made = switches.made.clone();
        services.switch_profile = Some(Box::new(move |chosen, reach| {
            let reach = match reach {
                ProfileReach::Folder => "folder",
                ProfileReach::Everywhere => "everywhere",
            };
            let chosen = chosen.map_or_else(|| "none".to_owned(), |p| p.name().to_owned());
            made.borrow_mut().push(format!("{chosen} {reach}"));
            Ok("Switched.".into())
        }));
        services.import_suggestions = Box::new(|typed| {
            [".env", ".env.local"]
                .into_iter()
                .filter(|s| s.starts_with(typed))
                .map(str::to_owned)
                .collect()
        });
        services.store_name = "Keychain".into();
        let mut screen = KeynookScreen::new(services);
        screen.reload(None);
        screen
    }

    /// Adds each as a profile's value of a name, as keynook add NAME --profile does.
    fn add_profile_keys(&self, keys: &[(&str, &str)]) {
        for (fills, profile) in keys {
            self.vault
                .add_to_profile(
                    &name(fills),
                    &Profile::new(profile).unwrap(),
                    &secret(&format!("value-of-{fills}-{profile}")),
                    KeyScope::Everywhere,
                )
                .unwrap();
        }
    }

    fn add_keys(&self, names: &[&str]) {
        for key in names {
            self.vault
                .add(
                    &name(key),
                    &secret(&format!("value-of-{key}")),
                    KeyScope::Everywhere,
                )
                .unwrap();
        }
    }

    fn copied(&self) -> Vec<String> {
        self.copied.borrow().clone()
    }

    fn advance(&self, seconds: f64) {
        self.clock.set(self.clock.get() + seconds);
    }
}

fn frame_at(screen: &mut KeynookScreen, width: usize, height: usize) -> Frame {
    screen.prepare(height);
    screen.frame(width, height)
}

fn frame(screen: &mut KeynookScreen) -> Frame {
    frame_at(screen, 100, 30)
}

fn joined(frame: &Frame) -> String {
    frame
        .lines
        .iter()
        .map(Line::plain)
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_at(screen: &mut KeynookScreen, width: usize, height: usize) -> String {
    joined(&frame_at(screen, width, height))
}

fn text(screen: &mut KeynookScreen) -> String {
    text_at(screen, 100, 30)
}

/// The line that shows the key at `index` in the list.
fn row_line(index: usize, frame: &Frame) -> Option<usize> {
    frame
        .targets
        .iter()
        .find(|t| t.click == Click::Row(index))
        .map(|t| usize::try_from(t.row).unwrap())
}

/// The line that shows `text`.
fn line(text: &str, frame: &Frame) -> Option<usize> {
    frame.lines.iter().position(|l| l.plain().contains(text))
}

/// The column, in characters, where `text` starts on line `row`.
fn column(text: &str, row: usize, frame: &Frame) -> Option<usize> {
    let plain = frame.lines[row].plain();
    plain.find(text).map(|at| plain[..at].chars().count())
}

/// Whether the button labelled `label` shows focused.
fn is_focused(label: &str, frame: &Frame) -> bool {
    let text = format!(" {label} ");
    frame.lines.iter().any(|l| {
        l.spans
            .iter()
            .any(|s| s.text == text && s.style.contains(Style::FOCUSED))
    })
}

fn press(screen: &mut KeynookScreen, keys: &[Key]) {
    for key in keys {
        screen.handle(key.clone());
    }
}

fn type_text(screen: &mut KeynookScreen, text: &str) {
    for character in text.chars() {
        screen.handle(Key::Character(character));
    }
}

fn mouse(action: MouseAction, column: usize, row: usize) -> Key {
    Key::Mouse(Mouse::new(action, 0, column, row))
}

fn ch(c: char) -> Key {
    Key::Character(c)
}

#[test]
fn search_sits_above_the_list_and_filters_it() {
    let f = fixture();
    f.add_keys(&["OPENAI_API_KEY", "GH_TOKEN", "STRIPE_SECRET"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('/')]);
    type_text(&mut screen, "tok");
    let found = frame(&mut screen);
    let search = line("/ tok", &found).unwrap();
    let header = line("Goes to", &found).unwrap();
    assert!(search < header);
    // The panel's border and padding, "/ " and what's typed.
    assert_eq!(
        found.caret,
        Some(Caret {
            row: search,
            column: 2 + 2 + 3,
            is_visible: true
        })
    );
    let shown = joined(&found);
    assert!(shown.contains("1 of 3 keys") && shown.contains("GH_TOKEN"));
    assert!(!shown.contains("STRIPE_SECRET"));
    press(&mut screen, &[Key::Enter, Key::Enter]);
    assert_eq!(f.copied(), ["GH_TOKEN"]);
    assert!(text(&mut screen).contains("Copied GH_TOKEN."));
    press(&mut screen, &[Key::Escape]);
    assert!(text(&mut screen).contains("STRIPE_SECRET"));
}

#[test]
fn the_selection_is_a_bar_that_needs_no_colour() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[Key::Down]);
    let shown = frame(&mut screen);
    let row = row_line(1, &shown).unwrap();
    // Everything inside the panel's border is part of the bar, which draws as reverse video
    // when the terminal's colours are unknown.
    let inside: Vec<_> = shown.lines[row]
        .spans
        .iter()
        .filter(|s| s.style.contains(Style::SELECTED))
        .cloned()
        .collect();
    assert!(
        inside
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>()
            .contains("B_KEY")
    );
    assert!(
        shown.lines[row]
            .spans
            .iter()
            .filter(|s| s.text.contains("KEY") || s.text.contains("everywhere"))
            .all(|s| s.style.contains(Style::SELECTED))
    );
    let other = row_line(0, &shown).unwrap();
    assert!(
        !shown.lines[other]
            .spans
            .iter()
            .any(|s| s.style.contains(Style::SELECTED))
    );
    let bar = Line::from_spans(inside).ansi(&Palette::plain());
    assert!(bar.contains("\u{1B}[7m") || bar.contains(";7m") || bar.contains("[7;"));
}

#[test]
fn with_the_terminals_colours_the_selection_is_a_surface_with_a_marker() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    f.session
        .values
        .lock()
        .unwrap()
        .insert("B_KEY".into(), "old".into());
    let mut screen = f.screen();
    screen.draws_surfaces = true;
    press(&mut screen, &[Key::Down]);
    let shown = frame(&mut screen);
    let row = row_line(1, &shown).unwrap();
    let spans: Vec<_> = shown.lines[row]
        .spans
        .iter()
        .filter(|s| s.style.contains(Style::SELECTED))
        .collect();
    assert!(
        spans
            .first()
            .is_some_and(|s| s.text == "▎" && s.style.contains(Style::ACCENT))
    );
    assert!(
        spans
            .iter()
            .any(|s| s.text == "B_KEY" && s.style.contains(Style::STRONG))
    );
    // The status keeps its colour on the selected row.
    assert!(
        spans
            .iter()
            .any(|s| s.text == "●" && s.style.contains(Style::WARN))
    );
    assert!(!spans.iter().any(|s| s.style.contains(Style::FOCUSED)));
    // A name split by a search match is bold all the way through.
    press(&mut screen, &[ch('/')]);
    type_text(&mut screen, "b_k");
    press(&mut screen, &[Key::Enter]);
    let selected = frame(&mut screen);
    let bold: String = selected
        .lines
        .iter()
        .flat_map(|l| l.spans.iter())
        .filter(|s| s.style.contains(Style::SELECTED) && s.style.contains(Style::STRONG))
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(bold, "B_KEY");
}

#[test]
fn adds_a_key_in_one_dialog_and_never_shows_the_value() {
    let f = fixture();
    f.add_keys(&["FIRST_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "gpt-key");
    let shown = frame(&mut screen);
    assert!(line("Add a key", &shown).is_some());
    let field = line("GPT_KEY", &shown).unwrap();
    assert!(shown.caret.is_some_and(|c| c.row == field && c.is_visible));
    press(
        &mut screen,
        &[Key::Enter, Key::Paste("sk-test-very-secret-1234".into())],
    );
    let typing = text(&mut screen);
    assert!(typing.contains("24 characters"));
    assert!(!typing.contains("secret"));
    press(
        &mut screen,
        &[Key::Enter, Key::Right, Key::Enter, Key::Enter],
    );
    // Enter on the options moves on, to Add key after the profile; only the button adds.
    assert_eq!(f.vault.names().unwrap(), [name("FIRST_KEY")]);
    assert!(is_focused("Add key", &frame(&mut screen)));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.scope(&name("GPT_KEY")).unwrap(), KeyScope::Shells);
    assert_eq!(
        f.vault.value(&name("GPT_KEY")).unwrap(),
        secret("sk-test-very-secret-1234")
    );
    let added = text(&mut screen);
    assert!(added.contains("Added GPT_KEY.") && added.contains("••••1234"));
    assert!(!added.contains("secret") && !added.contains("Add a key"));
    assert_eq!(screen.selected().map(|r| r.name), Some(name("GPT_KEY")));
    assert_eq!(f.session.values.lock().unwrap().get("GPT_KEY"), None);
}

#[test]
fn tab_moves_through_the_dialog_and_control_s_saves() {
    let f = fixture();
    let mut screen = f.screen();
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "NEW_KEY");
    press(
        &mut screen,
        &[Key::Tab, Key::Paste("value".into()), Key::Control('s')],
    );
    assert_eq!(
        f.vault.scope(&name("NEW_KEY")).unwrap(),
        KeyScope::Everywhere
    );
}

#[test]
fn the_arrows_reach_the_buttons_and_enter_presses_the_focused_one() {
    let f = fixture();
    let mut screen = f.screen();
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "ARROW_KEY");
    press(
        &mut screen,
        &[
            Key::Down,
            Key::Paste("value".into()),
            Key::Down,
            Key::Right,
            Key::Right,
            Key::Down,
            Key::Down,
        ],
    );
    // On Add key; left moves to Cancel and enter there cancels.
    assert!(is_focused("Add key", &frame(&mut screen)));
    press(&mut screen, &[Key::Left]);
    let shown = frame(&mut screen);
    assert!(is_focused("Cancel", &shown) && !is_focused("Add key", &shown));
    press(&mut screen, &[Key::Enter]);
    assert!(f.vault.names().unwrap().is_empty());
    assert!(!text(&mut screen).contains("─ Add a key "));
    // Up from the buttons goes back to the options without adding.
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "ARROW_KEY");
    press(
        &mut screen,
        &[
            Key::Tab,
            Key::Paste("value".into()),
            Key::Tab,
            Key::Tab,
            Key::Tab,
            Key::Up,
            Key::Up,
            Key::Left,
        ],
    );
    assert!(f.vault.names().unwrap().is_empty());
    assert!(!is_focused("Add key", &frame(&mut screen)));
    // Left on the options chose the one before "everywhere": "on demand".
    press(&mut screen, &[Key::Tab, Key::Tab, Key::Enter]);
    assert_eq!(
        f.vault.scope(&name("ARROW_KEY")).unwrap(),
        KeyScope::OnDemand
    );
}

#[test]
fn settings_change_at_once_with_the_arrows_and_clicks() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    saved.state.borrow_mut().open_at_login = true;
    press(&mut screen, &[ch(',')]);
    let shown = text_at(&mut screen, 100, 44);
    assert!(shown.contains("Terminals") && shown.contains("Clear clipboard after"));
    assert!(shown.contains("~/.zshrc is untouched."));
    saved.state.borrow_mut().open_at_login = false;
    assert!(shown.contains("0.3.3 is out") && shown.contains("Update to 0.3.3…"));
    assert!(shown.contains("Uninstall Keynook…"));
    press(&mut screen, &[Key::Left]);
    assert!(saved.state.borrow().terminals);
    assert!(text_at(&mut screen, 100, 44).contains("Terminals on."));
    press(&mut screen, &[Key::Down, Key::Left]);
    assert!(saved.state.borrow().open_at_login);
    // Profile everywhere, the clipboard and the accent sit between it and automatic updates.
    press(
        &mut screen,
        &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Left],
    );
    let shown = text_at(&mut screen, 100, 44);
    assert!(shown.contains("Updates are off for this test."));
    assert!(shown.contains("Settings"));
    press(&mut screen, &[Key::Up, Key::Up, Key::Right]);
    assert_eq!(saved.state.borrow().clipboard_seconds, 90);
    let drawn = frame_at(&mut screen, 100, 44);
    let row = line("15 s", &drawn).unwrap();
    let at = column("15 s", row, &drawn).unwrap();
    screen.respond(mouse(MouseAction::Press, at, row), &drawn);
    assert_eq!(saved.state.borrow().clipboard_seconds, 15);
    press(&mut screen, &[Key::Escape]);
    assert!(!text(&mut screen).contains("Clear clipboard after"));
}

#[test]
fn settings_checks_for_updates_and_offers_to_install_one() {
    let f = fixture();
    let saved = SavedSettings::new();
    saved.state.borrow_mut().newer_version = None;
    let mut screen = f.settings_screen(&saved);
    // Up from the first row wraps to Uninstall; once more is Check for updates.
    press(&mut screen, &[ch(','), Key::Up, Key::Up]);
    assert!(text_at(&mut screen, 100, 44).contains("Asks GitHub whether"));
    press(&mut screen, &[Key::Enter]);
    assert!(text_at(&mut screen, 100, 44).contains("Keynook 0.3.2 is the newest version."));
    *saved.available.borrow_mut() = Some("0.4.0".into());
    press(&mut screen, &[Key::Enter]);
    let offered = frame_at(&mut screen, 100, 40);
    let shown = joined(&offered);
    assert!(
        shown.contains("Update available")
            && shown.contains("Keynook 0.4.0 is out. You have 0.3.2.")
    );
    assert!(is_focused("Update now", &offered));
    // Later goes back to settings.
    press(&mut screen, &[Key::Left, Key::Enter]);
    assert!(text_at(&mut screen, 100, 44).contains("Clear clipboard after"));
    press(&mut screen, &[Key::Enter]);
    let still_open = screen.handle(Key::Enter);
    assert!(!still_open);
    assert_eq!(screen.exit, UiExit::Update("0.4.0".into()));
}

#[test]
fn what_the_pointer_is_over_lights_up_and_takes_the_hand() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    let mut screen = f.screen();
    let shown = frame(&mut screen);
    let row = line("B_KEY", &shown).unwrap();
    screen.respond(mouse(MouseAction::Move, 10, row), &shown);
    let shown = frame(&mut screen);
    assert_eq!(shown.pointer, Pointer::Pointer);
    assert!(
        shown.lines[row]
            .spans
            .iter()
            .any(|s| s.text.contains("B_KEY") && s.style.contains(Style::HOVERED))
    );
    assert!(
        !shown
            .lines
            .iter()
            .enumerate()
            .any(|(i, l)| i != row && l.spans.iter().any(|s| s.style.contains(Style::HOVERED)))
    );
    // The search box takes a text cursor; empty space, the plain pointer.
    let search = line("Search keys", &shown).unwrap();
    screen.respond(mouse(MouseAction::Move, 6, search), &shown);
    assert_eq!(frame(&mut screen).pointer, Pointer::Text);
    screen.respond(mouse(MouseAction::Move, 0, 0), &shown);
    let shown = frame(&mut screen);
    assert_eq!(shown.pointer, Pointer::Default);
    assert!(
        !shown
            .lines
            .iter()
            .any(|l| l.spans.iter().any(|s| s.style.contains(Style::HOVERED)))
    );
    // Moving never selects or copies.
    assert_eq!(screen.selected().map(|r| r.name), Some(name("A_KEY")));
    assert!(f.copied().is_empty());
}

#[test]
fn space_or_a_right_click_opens_the_actions_of_a_key() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch(' ')]);
    let shown = text(&mut screen);
    assert!(shown.contains("Copy the value") && shown.contains("Choose where it goes"));
    press(&mut screen, &[Key::Down, Key::Down, Key::Enter]);
    assert!(text(&mut screen).contains("A new value for A_KEY"));
    press(&mut screen, &[Key::Escape]);
    // A right click on B_KEY selects it and opens its actions; r renames.
    let drawn = frame(&mut screen);
    let row = line("B_KEY", &drawn).unwrap();
    screen.respond(
        Key::Mouse(Mouse::new(MouseAction::Press, 2, 10, row)),
        &drawn,
    );
    let shown = text(&mut screen);
    assert!(shown.contains("╭─ B_KEY") && shown.contains("Rename it"));
    press(&mut screen, &[ch('r')]);
    assert!(text(&mut screen).contains("New name for B_KEY"));
    press(&mut screen, &[Key::Escape]);
    // Clicking an action runs it.
    press(&mut screen, &[ch(' ')]);
    let menu = frame(&mut screen);
    let copy = line("Copy the value", &menu).unwrap();
    screen.respond(mouse(MouseAction::Press, 40, copy), &menu);
    assert_eq!(f.copied(), ["B_KEY"]);
}

#[test]
fn the_wheel_moves_through_settings() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(',')]);
    let shown = frame_at(&mut screen, 100, 50);
    // Five rows down from Terminals is Automatic updates.
    for _ in 0..5 {
        screen.respond(mouse(MouseAction::WheelDown, 40, 10), &shown);
    }
    press(&mut screen, &[Key::Left]);
    assert!(!saved.state.borrow().automatic_updates);
    assert!(text_at(&mut screen, 100, 50).contains("Updates are off for this test."));
}

#[test]
fn automatic_updates_say_when_this_copy_has_none() {
    let f = fixture();
    let saved = SavedSettings::new();
    saved.state.borrow_mut().automatic_updates = true;
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(','), Key::Up, Key::Up, Key::Up]);
    assert!(text_at(&mut screen, 100, 50).contains("New versions install by themselves"));
    saved.state.borrow_mut().no_automatic_updates = Some("APT updates this copy.".into());
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(','), Key::Up, Key::Up, Key::Up]);
    assert!(text_at(&mut screen, 100, 50).contains("APT updates this copy."));
}

#[test]
fn the_accent_colour_changes_at_once_and_shows_its_choices() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    // Up from Terminals: Uninstall, Check for updates, Automatic updates, Accent colour.
    press(&mut screen, &[ch(','), Key::Up, Key::Up, Key::Up, Key::Up]);
    let shown = frame_at(&mut screen, 100, 50);
    let options = line("terminal", &shown).unwrap();
    assert!(
        shown.lines[options]
            .spans
            .iter()
            .any(|s| s.style.contains(Style::SWATCH_VIOLET))
    );
    press(&mut screen, &[Key::Right]);
    assert_eq!(saved.state.borrow().accent, Accent::Blue);
    assert_eq!(screen.accent, Accent::Blue);
    assert!(text_at(&mut screen, 100, 50).contains("Accent colour: blue."));
}

#[test]
fn a_profile_everywhere_is_one_setting_and_every_setting_fits_a24_line_window() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(',')]);
    let shown = text_at(&mut screen, 80, 24);
    for title in [
        "Terminals",
        "Clear clipboard after",
        "Profile everywhere",
        "Accent colour",
    ] {
        assert!(shown.contains(title), "{title}");
    }
    assert!(shown.contains("Check for updates") || shown.contains("Update to"));
    assert!(shown.contains("Uninstall Keynook…"));
    press(&mut screen, &[Key::Down, Key::Down, Key::Right, Key::Right]);
    assert_eq!(saved.state.borrow().profile.as_deref(), Some("prod"));
    let after = text_at(&mut screen, 100, 44);
    assert!(after.contains("Profile prod on everywhere.") && after.contains("NAME_PROD"));
    press(&mut screen, &[Key::Left, Key::Left]);
    assert_eq!(saved.state.borrow().profile, None);
}

#[test]
fn a_new_version_opens_its_dialog_once_when_the_screen_opens() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    screen.offer_update("0.3.3");
    assert_eq!(
        *saved.changes.borrow(),
        [SettingsChange::UpdateOffered("0.3.3".into())]
    );
    assert!(text_at(&mut screen, 100, 40).contains("Update available"));
    press(&mut screen, &[Key::Escape]);
    let shown = text(&mut screen);
    assert!(!shown.contains("Update available") && shown.contains("keynook update"));
    assert_eq!(screen.exit, UiExit::Quit);
}

#[test]
fn the_first_open_offers_to_connect_terminals_and_apps() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    screen.offer_setup();
    let shown = text_at(&mut screen, 100, 40);
    assert!(shown.contains("Set up Keynook") && shown.contains("[x] Terminals"));
    assert!(is_focused("Set up", &frame_at(&mut screen, 100, 40)));
    // Untick apps, then enter on Set up.
    press(
        &mut screen,
        &[
            Key::Down,
            Key::Down,
            ch(' '),
            Key::Down,
            Key::Down,
            Key::Enter,
        ],
    );
    assert_eq!(
        *saved.changes.borrow(),
        [
            SettingsChange::SetupOffered,
            SettingsChange::Terminals(true)
        ]
    );
    assert!(text(&mut screen).contains("New terminals get your keys."));

    // Unticking Terminals says what terminals still get through Apps.
    let mut unticked = f.settings_screen(&SavedSettings::new());
    unticked.offer_setup();
    press(&mut unticked, &[Key::Up, Key::Up, Key::Up, ch(' ')]);
    let explained = text_at(&mut unticked, 100, 44);
    assert!(explained.contains("[ ] Terminals") && explained.contains("Leaves ~/.zshrc alone."));
    assert!(explained.contains("Terminal apps you open"));

    let later = SavedSettings::new();
    let mut declined = f.settings_screen(&later);
    declined.offer_setup();
    press(&mut declined, &[Key::Escape]);
    assert_eq!(*later.changes.borrow(), [SettingsChange::SetupOffered]);
}

#[test]
fn with_no_keys_the_starter_offers_to_import_those_found_in_a_startup_file() {
    let f = fixture();
    let mut services = ScreenServices::new(
        f.vault.clone(),
        |_, _| Ok(()),
        Vec::new,
        |path| {
            assert_eq!(path, "/home/.zshrc");
            Ok("export OPENAI_API_KEY=sk-found-1234\nalias ll='ls -l'\n".into())
        },
    );
    let settings = SavedSettings::new();
    services.settings = Some(SettingsAccess {
        load: Box::new(move || settings.state.borrow().clone()),
        apply: Box::new(|_| Ok(())),
        check_for_update: None,
    });
    services.plain_text_keys = Box::new(|| {
        vec![FoundKeys {
            file: "~/.zshrc".into(),
            path: "/home/.zshrc".into(),
            count: 1,
        }]
    });
    services.store_name = "Keychain".into();
    let mut screen = KeynookScreen::new(services);
    screen.reload(None);
    screen.offer_setup();
    press(&mut screen, &[Key::Enter]);
    // With no keys, the list itself offers the ways in, the keys found first.
    let shown = text_at(&mut screen, 100, 40);
    assert!(shown.contains("No keys yet"));
    assert!(shown.contains("› Import the key in ~/.zshrc"));
    assert!(shown.contains("Import a .env, .json or .csv file") && shown.contains("Add a key"));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.names().unwrap(), [name("OPENAI_API_KEY")]);
    assert!(text(&mut screen).contains("Imported 1 key"));
    assert!(!text(&mut screen).contains("sk-found"));
}

#[test]
fn uninstall_asks_with_keep_focused_and_offers_to_export_first() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(','), Key::Up, Key::Enter]);
    let shown = text_at(&mut screen, 100, 40);
    assert!(shown.contains("Uninstall Keynook") && shown.contains("your 2 keys"));
    assert!(is_focused("Keep Keynook", &frame_at(&mut screen, 100, 40)));
    // Enter on Keep Keynook goes back to Settings.
    let kept = screen.handle(Key::Enter);
    assert!(kept);
    assert!(text_at(&mut screen, 100, 44).contains("Clear clipboard after"));
    press(&mut screen, &[Key::Enter, Key::Right, Key::Enter]);
    let shown = text_at(&mut screen, 100, 40);
    assert!(shown.contains("Export keys"));
    type_text(&mut screen, "~/keys.json");
    press(&mut screen, &[Key::Enter]);
    assert_eq!(*saved.exported.borrow(), ["~/keys.json"]);
    assert!(is_focused("Uninstall", &frame_at(&mut screen, 100, 40)));
    let still_open = screen.handle(Key::Enter);
    assert!(!still_open);
    assert_eq!(screen.exit, UiExit::Uninstall);
}

#[test]
fn refuses_a_bad_or_taken_name_under_its_field() {
    let f = fixture();
    f.add_keys(&["TAKEN_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "taken_key");
    press(&mut screen, &[Key::Enter]);
    let shown = frame(&mut screen);
    let error = line("× TAKEN_KEY is already in Keynook.", &shown).unwrap();
    assert!(line("Value", &shown).unwrap() > error);
    press(&mut screen, &[Key::Control('u')]);
    type_text(&mut screen, "PATH");
    press(&mut screen, &[Key::Control('s')]);
    let shown = frame(&mut screen);
    assert!(line("reserved", &shown).is_some());
    press(&mut screen, &[Key::Escape]);
    assert_eq!(f.vault.names().unwrap(), [name("TAKEN_KEY")]);
    assert!(!text(&mut screen).contains("Add a key"));
}

#[test]
fn renames_in_a_dialog() {
    let f = fixture();
    f.add_keys(&["A_KEY", "OLD_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[Key::Down, ch('r')]);
    let shown = frame(&mut screen);
    assert!(line("New name for OLD_KEY", &shown).is_some());
    press(&mut screen, &[Key::WordLeft, Key::Control('u')]);
    type_text(&mut screen, "a-");
    press(&mut screen, &[Key::Enter]);
    assert!(text(&mut screen).contains("A_KEY is already in Keynook."));
    press(&mut screen, &[Key::Control('u')]);
    type_text(&mut screen, "new-");
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.names().unwrap(), [name("A_KEY"), name("NEW_KEY")]);
    assert!(text(&mut screen).contains("Renamed OLD_KEY to NEW_KEY."));
}

#[test]
fn gives_a_key_a_new_value_without_showing_it() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('e'), Key::Paste("new-value".into())]);
    let shown = text(&mut screen);
    assert!(shown.contains("A new value for A_KEY") && shown.contains("•••••••••  9 characters"));
    assert!(!shown.contains("new-value"));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.value(&name("A_KEY")).unwrap(), secret("new-value"));
}

#[test]
fn tab_shows_values_until_pressed_again_and_a_reopened_screen_hides_them() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    let mut screen = f.screen();
    assert!(!text(&mut screen).contains("value-of"));
    press(&mut screen, &[Key::Tab]);
    let shown = text(&mut screen);
    assert!(shown.contains("value-of-A_KEY") && shown.contains("value-of-B_KEY"));
    assert!(shown.contains("tab hide values"));
    // A new value shows as soon as it's saved.
    press(
        &mut screen,
        &[ch('e'), Key::Paste("changed".into()), Key::Enter],
    );
    assert!(text(&mut screen).contains("changed"));
    press(&mut screen, &[Key::Tab]);
    let hidden = text(&mut screen);
    assert!(!hidden.contains("value-of") && !hidden.contains("changed"));
    assert!(hidden.contains("tab show values"));
    press(&mut screen, &[Key::Tab]);
    let mut reopened = f.screen();
    assert!(!text(&mut reopened).contains("value-of"));
}

#[test]
fn chooses_the_scope_and_marks_the_current_one() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('s')]);
    let shown = text(&mut screen);
    assert!(shown.contains("Where should A_KEY go?") && shown.contains("everywhere  now"));
    press(&mut screen, &[ch('3'), Key::Enter]);
    assert_eq!(f.vault.scope(&name("A_KEY")).unwrap(), KeyScope::OnDemand);
    assert!(text(&mut screen).contains("on demand"));
}

#[test]
fn asks_before_deleting_with_keep_focused() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('d'), ch('n')]);
    assert_eq!(f.vault.names().unwrap(), [name("A_KEY")]);
    press(&mut screen, &[ch('d')]);
    let shown = frame(&mut screen);
    assert!(line("Delete A_KEY?", &shown).is_some());
    assert!(is_focused("Keep it", &shown));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.names().unwrap(), [name("A_KEY")]);
    press(&mut screen, &[ch('d'), Key::Right, Key::Enter]);
    assert!(f.vault.names().unwrap().is_empty());
    assert!(text(&mut screen).contains("Deleted A_KEY."));
}

#[test]
fn clicks_select_and_a_double_click_copies() {
    let f = fixture();
    f.add_keys(&["A_KEY", "B_KEY"]);
    let mut screen = f.screen();
    let shown = frame(&mut screen);
    let row = line("B_KEY", &shown).unwrap();
    let click = mouse(MouseAction::Press, 8, row);
    screen.respond(click.clone(), &shown);
    assert_eq!(screen.selected().map(|r| r.name), Some(name("B_KEY")));
    assert!(f.copied().is_empty());
    f.advance(0.2);
    screen.respond(click.clone(), &shown);
    assert_eq!(f.copied(), ["B_KEY"]);
    // A slow second click only selects.
    f.advance(5.0);
    let shown = frame(&mut screen);
    screen.respond(click.clone(), &shown);
    f.advance(1.0);
    screen.respond(click, &shown);
    assert_eq!(f.copied().len(), 1);
    // A click on the search box starts a search.
    let search = line("Search keys", &shown).unwrap();
    screen.respond(mouse(MouseAction::Press, 6, search), &shown);
    type_text(&mut screen, "A_");
    assert!(text(&mut screen).contains("1 of 2 keys"));
}

#[test]
fn hints_and_buttons_can_be_clicked_and_a_click_outside_closes_a_dialog() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    // Wide enough that the footer keeps the where-it-goes hint.
    let shown = frame_at(&mut screen, 140, 30);
    // The hints run along the bottom, under the panels' border.
    let hint_row = line("s where", &shown).unwrap();
    assert_eq!(hint_row, 29);
    assert!(shown.lines[hint_row - 1].plain().starts_with('╰'));
    assert!(shown.lines[hint_row].plain().starts_with(" ⏎ copy"));
    let scope = column("s where", hint_row, &shown).unwrap();
    screen.respond(mouse(MouseAction::Press, scope, hint_row), &shown);
    let shown = frame_at(&mut screen, 140, 30);
    let option = line("on demand", &shown).unwrap();
    let option_column = column("on demand", option, &shown).unwrap();
    screen.respond(mouse(MouseAction::Press, option_column, option), &shown);
    let shown = frame_at(&mut screen, 140, 30);
    let save = line(" Save ", &shown).unwrap();
    let save_column = column(" Save ", save, &shown).unwrap();
    screen.respond(mouse(MouseAction::Press, save_column + 1, save), &shown);
    assert_eq!(f.vault.scope(&name("A_KEY")).unwrap(), KeyScope::OnDemand);
    press(&mut screen, &[ch('s')]);
    let shown = frame_at(&mut screen, 140, 30);
    screen.respond(mouse(MouseAction::Press, 0, 0), &shown);
    assert!(!text(&mut screen).contains("Where should"));
}

#[test]
fn escape_never_quits_but_q_and_control_c_do() {
    let f = fixture();
    let mut screen = f.screen();
    let after_escape = screen.handle(Key::Escape);
    let after_second_escape = screen.handle(Key::Escape);
    let after_q = screen.handle(ch('q'));
    let after_control_c = screen.handle(Key::Control('c'));
    assert!(after_escape && after_second_escape);
    assert!(!after_q && !after_control_c);
}

#[test]
fn news_fades_but_a_problem_stays_until_the_next_key() {
    let f = fixture();
    f.add_keys(&["A_KEY", "FAIL_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[Key::Enter]);
    assert!(text(&mut screen).contains("Copied A_KEY."));
    f.advance(6.0);
    assert!(!text(&mut screen).contains("Copied A_KEY."));
    press(&mut screen, &[Key::Down, Key::Enter]);
    f.advance(600.0);
    assert!(text(&mut screen).contains("× The clipboard is busy."));
    press(&mut screen, &[Key::Up]);
    assert!(!text(&mut screen).contains("clipboard is busy"));
}

#[test]
fn imports_a_file_and_shows_the_checks() {
    let f = fixture();
    let mut screen = f.screen_with_file(Some("ONE_KEY=one\nTWO_KEY='two'\nHOME_DIR=$HOME\n"));
    press(&mut screen, &[ch('i')]);
    type_text(&mut screen, ".env");
    assert!(text(&mut screen).contains("Import keys"));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.vault.names().unwrap(), [name("ONE_KEY"), name("TWO_KEY")]);
    assert!(text(&mut screen).contains("Imported 2 keys, 1 skipped"));
    press(&mut screen, &[ch('c')]);
    assert!(text(&mut screen).contains("Every key has a value."));
    press(&mut screen, &[Key::Escape]);
    assert!(text(&mut screen).contains("ONE_KEY"));
}

#[test]
fn a_file_that_cant_be_read_is_explained_in_the_dialog() {
    let f = fixture();
    let mut screen = f.screen_with_file(None);
    press(&mut screen, &[ch('i')]);
    type_text(&mut screen, "missing.env");
    press(&mut screen, &[Key::Enter]);
    let shown = text(&mut screen);
    assert!(shown.contains("Import keys") && shown.contains("× Couldn't read missing.env."));
}

#[test]
fn never_draws_wider_or_taller_than_the_window() {
    for (width, height) in [(30, 8), (60, 14), (80, 24), (120, 40)] {
        let f = fixture();
        for index in 0..30 {
            f.vault
                .add(
                    &name(&format!("A_VERY_LONG_KEY_NAME_FOR_TESTING_{index}")),
                    &secret(&"v".repeat(40)),
                    KeyScope::Everywhere,
                )
                .unwrap();
        }
        let mut screen = f.screen();
        for keys in [
            vec![Key::End],
            vec![ch('s')],
            vec![Key::Escape, ch('d')],
            vec![Key::Escape, ch('a')],
            vec![Key::Escape, ch('?')],
        ] {
            press(&mut screen, &keys);
            let shown = frame_at(&mut screen, width, height);
            assert_eq!(shown.lines.len(), height, "{width}x{height} after {keys:?}");
            assert!(
                shown.lines.iter().all(|l| l.width() <= width),
                "{width}x{height} after {keys:?}"
            );
        }
        press(&mut screen, &[Key::Escape, Key::End]);
        let shown = frame_at(&mut screen, width, height);
        // The selection, on the last key, stays on screen.
        assert!(
            shown
                .lines
                .iter()
                .any(|l| l.spans.iter().any(|s| s.style.contains(Style::SELECTED))),
            "{width}x{height}"
        );
    }
}

#[test]
fn profile_keys_sit_under_their_name_with_the_one_in_use_marked() {
    let f = fixture();
    f.add_keys(&["STRIPE_KEY"]);
    f.add_profile_keys(&[
        ("STRIPE_KEY", "dev"),
        ("STRIPE_KEY", "prod"),
        ("DATABASE_URL", "dev"),
        ("DATABASE_URL", "prod"),
    ]);
    // Ending in _DEV puts nothing in dev: this key stands alone.
    f.add_keys(&["API_KEY_21ST_DEV"]);
    let mut screen = f.profile_screen(demo_shop(), &Switches::default());
    let shown = text(&mut screen);
    let lines: Vec<&str> = shown.split('\n').collect();
    let stripe = lines
        .iter()
        .position(|l| l.contains("▾STRIPE_KEY "))
        .unwrap();
    assert!(
        lines[stripe + 1].contains("├─  dev  STRIPE_KEY_DEV")
            && lines[stripe + 1].contains("◆ in use")
    );
    assert!(
        lines[stripe + 2].contains("└─  prod  STRIPE_KEY_PROD")
            && !lines[stripe + 2].contains("in use")
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("   API_KEY_21ST_DEV ") && !l.contains("─"))
    );
    assert!(!shown.contains("API_KEY_21ST "));
    // A name with only profile keys still heads them.
    assert!(
        lines
            .iter()
            .any(|l| l.contains("▾DATABASE_URL ") && l.contains("2 profiles"))
    );
    // Left folds a name's profile keys away; right brings them back.
    fn dev_lines(screen: &mut KeynookScreen) -> usize {
        text_at(screen, 80, 30)
            .split('\n')
            .filter(|l| l.contains("─  dev  "))
            .count()
    }
    press(&mut screen, &[Key::Left]);
    assert_eq!(dev_lines(&mut screen), 1);
    assert!(text_at(&mut screen, 80, 30).contains("▸STRIPE_KEY"));
    press(&mut screen, &[Key::Right]);
    assert_eq!(dev_lines(&mut screen), 2);
    // On a name without a key of its own, enter folds too.
    press(&mut screen, &[Key::Down, Key::Down, Key::Down, Key::Enter]);
    assert!(text_at(&mut screen, 80, 30).contains("▸DATABASE_URL") && dev_lines(&mut screen) == 1);
}

#[test]
fn the_header_names_the_profile_and_prod_tints_it() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.profile_screen(demo_shop(), &Switches::default());
    let header = frame(&mut screen).lines[0].clone();
    assert!(header.plain().contains("keynook") && header.plain().contains("◆ dev"));
    assert!(header.plain().contains("this folder") && header.plain().contains("in demo-shop"));
    assert!(
        !header
            .spans
            .iter()
            .any(|s| s.style.contains(Style::PROD_BAR))
    );
    let mut screen = f.profile_screen(
        ProfileView {
            profile: Some(Profile::prod()),
            source: Some(ProfileSource::Everywhere),
            profiles: vec![Profile::dev(), Profile::prod()],
            ..ProfileView::default()
        },
        &Switches::default(),
    );
    let header = frame(&mut screen).lines[0].clone();
    assert!(header.plain().contains("◆ PROD") && header.plain().contains("everywhere"));
    assert!(
        header
            .spans
            .iter()
            .any(|s| s.style.contains(Style::PROD_BAR))
    );
}

#[test]
fn the_profile_dialog_switches_the_folder_or_everywhere() {
    let f = fixture();
    f.add_profile_keys(&[("STRIPE_KEY", "dev"), ("STRIPE_KEY", "prod")]);
    let switches = Switches::default();
    let mut screen = f.profile_screen(demo_shop(), &switches);
    // p opens the Profiles page, on dev, the one that's on; enter on prod opens the switch,
    // which says which names change.
    press(&mut screen, &[ch('p')]);
    let shown = text(&mut screen);
    assert!(shown.contains("╭─ Profiles") && shown.contains("New profile"));
    assert!(shown.contains("on this folder · 1 key"));
    press(&mut screen, &[Key::Down, Key::Down, Key::Enter]);
    let shown = text(&mut screen);
    assert!(shown.contains("this folder") && shown.contains("everywhere"));
    assert!(shown.contains("STRIPE_KEY") && shown.contains("dev → prod"));
    assert!(shown.contains("Switch to prod"));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(*switches.made.borrow(), ["prod folder"]);
    let shown = text(&mut screen);
    assert!(shown.contains("Switched.") && shown.contains("╭─ Profiles"));
    // Again on prod: up to Where, right to everywhere, up to the profile, left twice to none.
    press(
        &mut screen,
        &[
            Key::Down,
            Key::Down,
            Key::Enter,
            Key::Up,
            Key::Up,
            Key::Right,
            Key::Up,
            Key::Left,
            Key::Left,
            Key::Enter,
        ],
    );
    assert_eq!(*switches.made.borrow(), ["prod folder", "none everywhere"]);
    // Escape goes back to the keys.
    press(&mut screen, &[Key::Escape]);
    assert!(text(&mut screen).contains("╭─ Keys"));
}

#[test]
fn commands_find_actions_and_keys_by_name() {
    let f = fixture();
    f.add_keys(&["OPENAI_API_KEY", "GH_TOKEN"]);
    let mut screen = f.profile_screen(ProfileView::default(), &Switches::default());
    press(&mut screen, &[Key::Control('k')]);
    let shown = text(&mut screen);
    assert!(shown.contains("Commands") && shown.contains("Add a key"));
    type_text(&mut screen, "gh_t");
    let shown = text(&mut screen);
    assert!(shown.contains("Copy GH_TOKEN") && !shown.contains("Add a key"));
    press(&mut screen, &[Key::Enter]);
    assert_eq!(f.copied(), ["GH_TOKEN"]);
    press(&mut screen, &[Key::Control('k')]);
    type_text(&mut screen, "import");
    press(&mut screen, &[Key::Enter]);
    assert!(text(&mut screen).contains("Import keys"));
}

#[test]
fn adding_for_a_profile_saves_its_key() {
    let f = fixture();
    let mut screen = f.profile_screen(demo_shop(), &Switches::default());
    press(&mut screen, &[ch('a')]);
    type_text(&mut screen, "api-key");
    press(
        &mut screen,
        &[Key::Tab, Key::Paste("value".into()), Key::Tab, Key::Tab],
    );
    assert!(text(&mut screen).contains("Saved as API_KEY."));
    press(&mut screen, &[Key::Right, Key::Right]);
    assert!(text(&mut screen).contains("Saved as API_KEY_PROD: fills API_KEY when prod is on."));
    press(&mut screen, &[Key::Control('s')]);
    assert_eq!(f.vault.names().unwrap(), [name("API_KEY_PROD")]);
}

#[test]
fn a_wide_screen_keeps_the_keys_in_one_panel_with_a_sentence_under_them() {
    let f = fixture();
    f.add_profile_keys(&[("DATABASE_URL", "dev"), ("DATABASE_URL", "prod")]);
    let mut screen = f.profile_screen(demo_shop(), &Switches::default());
    let shown = text_at(&mut screen, 160, 30);
    assert!(!shown.contains("╭─ DATABASE_URL ") && !shown.contains("Used by"));
    assert!(shown.contains("DATABASE_URL gets the dev value in this folder."));
    // Control keys are spelled out, in the words this system's keyboards use, not drawn as ⌃.
    assert!(shown.contains(&format!("{} commands", labels::COMMANDS)) && !shown.contains('⌃'));
}

#[test]
fn the_pointer_over_a_selected_row_or_a_focused_button_draws_no_underline() {
    let tones = Tones::new(Rgb::hex(0xD4D4D4), Rgb::hex(0x141414), true, Accent::Violet);
    let palette = Palette {
        colors: true,
        tones: Some(tones),
        accent: Accent::Violet,
    };
    for style in [Style::SELECTED, Style::FOCUSED, Style::NONE] {
        let codes = (style | Style::HOVERED).codes(&palette);
        assert!(!codes.iter().any(|c| c == "4"), "{style:?}");
    }
    // Without colours the pointer still shows, as an underline.
    assert!(
        Style::HOVERED
            .codes(&Palette::plain())
            .iter()
            .any(|c| c == "4")
    );
}

#[test]
fn a_dialog_dims_the_screen_and_casts_a_shadow() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('d')]);
    let shown = frame(&mut screen);
    let title = line("Delete A_KEY?", &shown).unwrap();
    assert!(
        shown.lines[title]
            .spans
            .iter()
            .any(|s| s.style.contains(Style::RAISED))
    );
    assert!(
        shown.lines[0]
            .spans
            .iter()
            .all(|s| s.style.contains(Style::SCRIM))
    );
    assert!(
        shown
            .lines
            .iter()
            .any(|l| l.spans.iter().any(|s| s.style.contains(Style::SHADOW)))
    );
    // The hints still work and aren't dimmed.
    assert!(
        !shown.lines[29]
            .spans
            .iter()
            .any(|s| s.style.contains(Style::SCRIM))
    );
}

#[test]
fn tab_completes_the_file_to_import() {
    let f = fixture();
    let mut screen = f.profile_screen(ProfileView::default(), &Switches::default());
    press(&mut screen, &[ch('i')]);
    type_text(&mut screen, ".env.");
    assert!(text(&mut screen).contains(".env.local"));
    press(&mut screen, &[Key::Tab]);
    assert!(text(&mut screen).contains(" .env.local "));
}

#[test]
fn the_add_dialog_keeps_its_buttons_in_a_short_window() {
    let f = fixture();
    let mut screen = f.screen();
    press(&mut screen, &[ch('a')]);
    assert!(text_at(&mut screen, 80, 24).contains("Add key"));
}

#[test]
fn the_profiles_page_makes_renames_and_deletes_profiles() {
    let f = fixture();
    f.add_profile_keys(&[("DB_URL", "dev")]);
    let mut screen = f.screen();
    press(&mut screen, &[ch('p')]);
    let shown = text(&mut screen);
    assert!(shown.contains("dev") && shown.contains("prod") && shown.contains("New profile"));
    assert!(shown.contains("DB_URL") && shown.contains("← DB_URL_DEV"));
    press(&mut screen, &[ch('n')]);
    type_text(&mut screen, "Staging");
    press(&mut screen, &[Key::Enter]);
    assert!(text(&mut screen).contains("Made the profile staging."));
    let profiles = |f: &Fixture| f.vault.profile_book().unwrap().profiles;
    assert_eq!(profiles(&f).last().unwrap().name(), "staging");
    // The cursor sits on the new profile: rename it.
    press(&mut screen, &[ch('r'), Key::Control('u')]);
    type_text(&mut screen, "qa");
    press(&mut screen, &[Key::Enter]);
    assert_eq!(profiles(&f).last().unwrap().name(), "qa");
    // A name that's taken is refused in the dialog.
    press(&mut screen, &[ch('n')]);
    type_text(&mut screen, "dev");
    press(&mut screen, &[Key::Enter]);
    assert!(text(&mut screen).contains("There's already a profile called dev."));
    press(&mut screen, &[Key::Escape]);
    // Deleting dev keeps its key, as a key of its own.
    press(&mut screen, &[Key::Up, Key::Up, Key::Up]);
    press(&mut screen, &[ch('d')]);
    assert!(text(&mut screen).contains("Delete the profile dev?"));
    press(&mut screen, &[ch('y')]);
    assert!(text(&mut screen).contains("Its key stays, as a key of its own."));
    assert!(!profiles(&f).contains(&Profile::dev()));
    assert!(f.vault.is_registered(&name("DB_URL_DEV")).unwrap());
}

#[test]
fn a_key_goes_into_a_profile_only_when_put_there() {
    let f = fixture();
    f.add_keys(&["API_KEY_21ST_DEV"]);
    let mut screen = f.screen();
    assert!(!text(&mut screen).contains("├─"));
    // On dev, a puts a key in: the name it fills is guessed from the key's ending.
    press(&mut screen, &[ch('p'), ch('a')]);
    let shown = text(&mut screen);
    assert!(shown.contains("Put a key in dev") && shown.contains("API_KEY_21ST_DEV"));
    press(&mut screen, &[Key::Enter, Key::Enter]);
    let book = f.vault.profile_book().unwrap();
    assert_eq!(
        book.key_for(&name("API_KEY_21ST"), &Profile::dev()),
        Some(&name("API_KEY_21ST_DEV"))
    );
    press(&mut screen, &[Key::Escape]);
    assert!(text(&mut screen).contains("▾API_KEY_21ST"));
    // t on the key takes it out again.
    press(&mut screen, &[ch('p'), Key::Down, ch('t')]);
    assert!(text(&mut screen).contains("API_KEY_21ST_DEV is a key of its own now"));
    assert!(f.vault.profile_book().unwrap().members.is_empty());
}

#[test]
fn publishing_moved_to_the_command_list() {
    let f = fixture();
    f.add_keys(&["A_KEY"]);
    let mut screen = f.screen();
    press(&mut screen, &[Key::Control('k')]);
    type_text(&mut screen, "publish");
    let shown = text(&mut screen);
    assert!(shown.contains("Publish keys to apps"));
    press(&mut screen, &[Key::Enter]);
    assert!(!text(&mut screen).contains("╭─ Profiles"));
}

#[test]
fn each_setting_explains_itself_under_its_row_at_the_same_indent() {
    let f = fixture();
    let saved = SavedSettings::new();
    let mut screen = f.settings_screen(&saved);
    press(&mut screen, &[ch(',')]);
    // Wide enough that a column beside the rows would fit: the explanation still goes under.
    let lines_at = |screen: &mut KeynookScreen| -> Vec<String> {
        text_at(screen, 160, 44)
            .split('\n')
            .map(str::to_owned)
            .collect()
    };
    let shown = lines_at(&mut screen);
    let row = shown.iter().position(|l| l.contains("Terminals")).unwrap();
    assert!(!shown[row].contains("New terminals") && !shown[row].contains("untouched"));
    let explained = &shown[row + 1];
    let indent = explained.find(|c: char| c != ' ' && c != '│').unwrap();
    // Down to Version: its explanation sits under it, apart from the button.
    for _ in 0..6 {
        press(&mut screen, &[Key::Down]);
    }
    let shown = lines_at(&mut screen);
    let row = shown.iter().position(|l| l.contains("Version")).unwrap();
    assert!(!shown[row].contains("Asks GitHub") && !shown[row].contains("installs"));
    assert_eq!(
        shown[row + 1].find(|c: char| c != ' ' && c != '│').unwrap(),
        indent
    );
    // And Uninstall, at the same indent.
    press(&mut screen, &[Key::Down]);
    let shown = lines_at(&mut screen);
    let row = shown
        .iter()
        .position(|l| l.contains("Uninstall Keynook…"))
        .unwrap();
    assert!(shown[row + 1].contains("Removes everything Keynook"));
    assert_eq!(
        shown[row + 1].find(|c: char| c != ' ' && c != '│').unwrap(),
        indent
    );
}
