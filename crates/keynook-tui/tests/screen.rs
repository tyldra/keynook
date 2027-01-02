//! Drives the full-screen view through keys and reads what it would draw.

use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use keynook_core::paths::KeynookEnvironment;
use keynook_core::project::{EnvName, Project};
use keynook_core::release_notes::ReleaseNotes;
use keynook_core::store::MemoryStore;
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};
use keynook_tui::{
    Automatic, Found, Host, MIN_HEIGHT, MIN_WIDTH, Mode, News, Offer, Page, Progress, Row,
    SETTINGS_ROWS, SHAKE_FRAMES, Screen, Tone, Updates, render, text,
};

const VALUE: &str = "sk-live-abcdefghijklmnop";

struct TestHost {
    keynook: Keynook,
    project: Option<Project>,
    copied: Cell<usize>,
    backups: std::cell::RefCell<Vec<String>>,
    offer: std::cell::RefCell<Option<Offer>>,
    /// What the view asked of a newer version.
    asked: std::cell::RefCell<Vec<String>>,
    /// How far an update in the view is; none when it happens once the view has closed.
    progress: std::cell::RefCell<Option<Progress>>,
    news: std::cell::RefCell<Option<News>>,
    automatic: std::cell::RefCell<Automatic>,
    /// What updating terminals and apps after a change fails with.
    sync_fails: Cell<Option<&'static str>>,
}

impl TestHost {
    fn synced(&self) -> Result<(), KeynookError> {
        self.sync_fails
            .get()
            .map_or(Ok(()), |why| Err(KeynookError::new(why)))
    }
}

impl Host for TestHost {
    fn keynook(&self) -> &Keynook {
        &self.keynook
    }
    fn project(&self) -> Option<Project> {
        self.project.clone()
    }
    fn copy(&self, _: &SecretValue, _: u64) -> Result<(), KeynookError> {
        self.copied.set(self.copied.get() + 1);
        Ok(())
    }
    fn shared_changed(&self, _: Option<&KeyName>) -> Result<(), KeynookError> {
        self.synced()
    }
    fn shells_changed(&self) -> Result<(), KeynookError> {
        self.synced()
    }
    fn set_up_agents(&self) -> Result<String, KeynookError> {
        Ok("done for Claude Code".into())
    }
    fn offer(&self) -> Option<Offer> {
        self.offer.borrow().clone()
    }
    fn news(&self) -> Option<News> {
        self.news.take()
    }
    fn update(&self) -> Result<Updates, KeynookError> {
        self.asked.borrow_mut().push("update".into());
        Ok(match *self.progress.borrow() {
            Some(_) => Updates::InTheView,
            None => Updates::OnceClosed,
        })
    }
    fn progress(&self) -> Progress {
        self.progress.borrow().clone().unwrap()
    }
    fn stop_update(&self) {
        self.asked.borrow_mut().push("stop".into());
    }
    fn put_off(&self, version: &str, skip: bool) -> Result<(), KeynookError> {
        let what = if skip { "skip" } else { "later" };
        self.asked.borrow_mut().push(format!("{what} {version}"));
        self.offer.take();
        Ok(())
    }
    fn whats_new(&self, version: &str) -> Result<(), KeynookError> {
        self.asked.borrow_mut().push(format!("new {version}"));
        Ok(())
    }
    fn automatic_updates(&self) -> Automatic {
        self.automatic.borrow().clone()
    }
    fn set_automatic_updates(&self, on: bool) -> Result<String, KeynookError> {
        self.automatic.replace(Automatic::Switch(on));
        Ok(format!("automatic: {on}"))
    }
    fn check_updates(&self) -> Result<Found, KeynookError> {
        Ok(Found::Newer(offer()))
    }
    fn backup(&self, passphrase: &SecretValue) -> Result<String, KeynookError> {
        self.backups
            .borrow_mut()
            .push(passphrase.exposed().to_owned());
        Ok("Saved 3 keys".into())
    }
    fn share(&self, name: &KeyName, on: bool) -> Result<String, KeynookError> {
        let file = self.keynook.shared_keys();
        let mut keys = file.load();
        if on {
            keys.insert(name.clone());
        } else {
            keys.remove(name);
        }
        file.save(&keys)?;
        Ok(format!("shared: {on}"))
    }
}

fn notes() -> ReleaseNotes {
    ReleaseNotes {
        about: Some("Profiles, and quieter panels.".into()),
        action: None,
        changes: vec![
            "Profiles give each project its own dev, qa and prod values, served as .env files."
                .into(),
            "The second change.".into(),
            "The third change.".into(),
            "The fourth change.".into(),
        ],
    }
}

fn offer() -> Offer {
    Offer {
        version: "9.1.0".into(),
        current: "9.0.0".into(),
        notes: notes(),
        note: Some("Homebrew installs it, then Keynook opens again.".into()),
        can_update: true,
    }
}

fn host(home: &Path) -> TestHost {
    let host = new_host(home);
    host.keynook.mark_welcomed().unwrap();
    host
}

fn new_host(home: &Path) -> TestHost {
    let root = home.join("app");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(".env.example"),
        "OPENAI_API_KEY=\nGH_TOKEN=\nPORT=\n",
    )
    .unwrap();
    TestHost {
        keynook: Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(MemoryStore::with(&[
                ("OPENAI_API_KEY", VALUE),
                ("STRIPE_KEY", "rk_test_1234567890"),
            ])),
            store_name: "test store",
        },
        project: Some(Project::find(&root)),
        copied: Cell::new(0),
        backups: Default::default(),
        offer: Default::default(),
        asked: Default::default(),
        progress: Default::default(),
        news: Default::default(),
        automatic: Automatic::Switch(true).into(),
        sync_fails: Cell::new(None),
    }
}

fn press(screen: &mut Screen, host: &TestHost, code: KeyCode) {
    screen.handle(KeyEvent::new(code, KeyModifiers::NONE), host);
}

fn type_text(screen: &mut Screen, host: &TestHost, text: &str) {
    for c in text.chars() {
        press(screen, host, KeyCode::Char(c));
    }
}

fn select(screen: &mut Screen, host: &TestHost, name: &str) {
    for _ in 0..10 {
        if screen.selected_key().map(KeyName::as_str) == Some(name) {
            return;
        }
        press(screen, host, KeyCode::Down);
    }
    panic!("{name} isn't in the list");
}

/// The profiles drawn as chips: in a panel, the panel's own, since everything behind it is dimmed.
fn chips(screen: &mut Screen) -> Vec<String> {
    render(screen, 100, 30)
        .iter()
        .flatten()
        .filter(|s| s.tone == Tone::Chip)
        .map(|s| s.text.trim().to_owned())
        .collect()
}

/// The tone `word` is drawn in, on the first line that has `on`.
fn tone_in(screen: &mut Screen, on: &str, word: &str) -> Option<Tone> {
    let lines = render(screen, 100, 30);
    let line = lines.iter().find(|line| text(line).contains(on))?;
    let cells: Vec<(char, Tone)> = line
        .iter()
        .flat_map(|s| s.text.chars().map(move |c| (c, s.tone)))
        .collect();
    let chars: String = cells.iter().map(|(c, _)| c).collect();
    let at = chars.find(word)?;
    Some(cells[chars[..at].chars().count()].1)
}

/// The tone of the first piece of text that is exactly `piece`.
fn tone_of(screen: &mut Screen, piece: &str) -> Option<Tone> {
    render(screen, 100, 30)
        .iter()
        .flatten()
        .find(|s| s.text == piece)
        .map(|s| s.tone)
}

fn drawn(screen: &mut Screen) -> String {
    render(screen, 100, 24)
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn opens_with_values_hidden_and_the_project_first() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    let shown = drawn(&mut screen);
    assert!(!shown.contains(VALUE), "{shown}");
    assert!(shown.contains("app"));
    assert!(
        shown.contains("GH_TOKEN"),
        "a missing key the project reads is listed"
    );
    assert!(shown.contains("missing"));
    assert!(!shown.contains("PORT"), "settings-like names stay out");
    assert!(shown.contains("STRIPE_KEY"));
    assert_eq!(screen.selected_key().map(KeyName::as_str), Some("GH_TOKEN"));
}

#[test]
fn tab_shows_every_value_at_once_and_hides_them_again() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    assert!(!drawn(&mut screen).contains(VALUE));
    // From a missing key's row, too: tab is about the whole list.
    press(&mut screen, &host, KeyCode::Tab);
    let shown = drawn(&mut screen);
    assert!(shown.contains(VALUE), "{shown}");
    assert!(
        shown.contains("rk_test_1234567890"),
        "every value shows, not only the selected one"
    );
    assert!(shown.contains("values showing"), "the header says so");
    press(&mut screen, &host, KeyCode::Down);
    assert!(
        drawn(&mut screen).contains(VALUE),
        "moving keeps them shown"
    );
    press(&mut screen, &host, KeyCode::Tab);
    let hidden = drawn(&mut screen);
    assert!(
        !hidden.contains(VALUE) && !hidden.contains("rk_test_1234567890"),
        "tab again hides them"
    );
    press(&mut screen, &host, KeyCode::Tab);
    assert!(drawn(&mut screen).contains(VALUE), "tab shows them again");
    press(&mut screen, &host, KeyCode::Esc);
    assert!(!drawn(&mut screen).contains(VALUE), "escape hides them");
}

#[test]
fn enter_on_a_missing_key_asks_for_its_value_without_echoing_it() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    assert_eq!(screen.selected_key().map(KeyName::as_str), Some("GH_TOKEN"));
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "ghp_secretsecret");
    assert!(!drawn(&mut screen).contains("ghp_secretsecret"));
    press(&mut screen, &host, KeyCode::Enter);
    let stored = host
        .keynook
        .value(&KeyName::new("GH_TOKEN").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(stored.exposed(), "ghp_secretsecret");
    assert!(drawn(&mut screen).contains("Added GH_TOKEN"));
}

#[test]
fn enter_copies_the_selected_value() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(host.copied.get(), 1);
    let shown = drawn(&mut screen);
    assert!(shown.contains("Copied OPENAI_API_KEY"), "{shown}");
    assert!(!shown.contains(VALUE), "copying shows nothing");
}

#[test]
fn add_edit_and_delete_open_a_panel_over_the_dimmed_list() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    for (key, title) in [
        ('a', "New key"),
        ('e', "Edit OPENAI_API_KEY"),
        ('r', "Rename OPENAI_API_KEY"),
        ('d', "Delete OPENAI_API_KEY"),
        ('w', "Share OPENAI_API_KEY"),
    ] {
        press(&mut screen, &host, KeyCode::Char(key));
        let lines = render(&mut screen, 100, 30);
        let row = lines
            .iter()
            .find(|l| text(l).contains(title))
            .unwrap_or_else(|| panic!("no {title}"));
        assert!(text(row).contains('│'), "{title} sits inside the frame");
        let top: Vec<char> = lines
            .iter()
            .map(text)
            .find(|l| l.contains('╭'))
            .unwrap()
            .chars()
            .collect();
        let left = top.iter().position(|&c| c == '╭').unwrap();
        let right = 100 - 1 - top.iter().position(|&c| c == '╮').unwrap();
        assert!(
            left.abs_diff(right) <= 1,
            "{title}'s panel is centred: {left} and {right}"
        );
        // A tall panel covers some of the list; whatever shows of it is dimmed.
        let spans = || lines.iter().flatten();
        assert!(
            spans().any(
                |s| (s.text.contains("STRIPE_KEY") || s.text.contains("OPENAI_API_KEY"))
                    && s.tone == Tone::Dim
            ),
            "{title} leaves some of the list in view, dimmed"
        );
        assert!(
            spans()
                .filter(|s| s.text.contains("STRIPE_KEY"))
                .all(|s| s.tone == Tone::Dim),
            "the list behind {title} is dimmed"
        );
        press(&mut screen, &host, KeyCode::Esc);
        assert_eq!(screen.mode, Mode::Browse);
    }
}

#[test]
fn search_narrows_the_list() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('/'));
    type_text(&mut screen, &host, "stripe");
    let lines: Vec<String> = render(&mut screen, 100, 24).iter().map(text).collect();
    let header = lines.iter().position(|l| l.contains("Profiles")).unwrap();
    let search = lines.iter().position(|l| l.contains("/ stripe")).unwrap();
    assert_eq!(
        search,
        header + 2,
        "a blank line above the search: {lines:?}"
    );
    assert!(
        lines[search + 1].trim().is_empty(),
        "and one below: {lines:?}"
    );
    assert!(lines[search].contains("1 match"), "it counts: {lines:?}");
    // A tall window gives it more air.
    let tall: Vec<String> = render(&mut screen, 100, 44).iter().map(text).collect();
    let header = tall.iter().position(|l| l.contains("Profiles")).unwrap();
    assert_eq!(
        tall.iter().position(|l| l.contains("/ stripe")),
        Some(header + 3)
    );
    assert!(tall[header + 4].trim().is_empty() && tall[header + 5].trim().is_empty());
    let shown = lines.join("\n");
    assert!(shown.contains("STRIPE_KEY"));
    assert!(!shown.contains("OPENAI_API_KEY"));
    press(&mut screen, &host, KeyCode::Down);
    assert_eq!(screen.mode, Mode::Search, "moving keeps the search open");
    press(&mut screen, &host, KeyCode::Enter);
    let lines: Vec<String> = render(&mut screen, 100, 24).iter().map(text).collect();
    assert!(
        lines.iter().any(|l| l.contains("/ stripe")),
        "the filter stays after enter"
    );
    press(&mut screen, &host, KeyCode::Char('/'));
    type_text(&mut screen, &host, "zz");
    assert!(drawn(&mut screen).contains("no matches"));
    press(&mut screen, &host, KeyCode::Esc);
    press(&mut screen, &host, KeyCode::Char('/'));
    assert!(drawn(&mut screen).contains("type part of a name"));
    press(&mut screen, &host, KeyCode::Esc);
    let cleared = drawn(&mut screen);
    assert!(
        cleared.contains("OPENAI_API_KEY") && !cleared.contains("/ stripe"),
        "esc clears it"
    );
}

#[test]
fn a_paste_goes_in_the_prompt_whole_and_runs_nothing_on_the_list() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    screen.paste("dy", &host);
    assert_eq!(screen.mode, Mode::Browse);

    press(&mut screen, &host, KeyCode::Char('e'));
    screen.paste("first-line\ndy", &host);
    assert!(drawn(&mut screen).contains("more than one line"));
    screen.paste("rk_test_pasted\n", &host);
    press(&mut screen, &host, KeyCode::Enter);
    let value = |name: &str| {
        let name = KeyName::new(name).unwrap();
        host.keynook.value(&name).unwrap().unwrap()
    };
    assert_eq!(value("STRIPE_KEY").exposed(), "rk_test_pasted");

    press(&mut screen, &host, KeyCode::Char('/'));
    screen.paste("str-ipe", &host);
    assert_eq!(screen.search, "stripe");
}

#[test]
fn ctrl_with_a_letter_types_nothing() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    let typed = |screen: &Screen| match &screen.mode {
        Mode::Prompt { text, .. } => text.clone(),
        other => panic!("no prompt: {other:?}"),
    };
    let key = |modifiers| KeyEvent::new(KeyCode::Char('v'), modifiers);
    screen.handle(key(KeyModifiers::CONTROL), &host);
    assert_eq!(typed(&screen), "");
    // AltGr arrives as ctrl and alt, and types.
    screen.handle(key(KeyModifiers::CONTROL | KeyModifiers::ALT), &host);
    assert_eq!(typed(&screen), "V");
}

#[test]
fn a_change_that_didnt_reach_terminals_and_apps_says_so() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let name = KeyName::new("STRIPE_KEY").unwrap();
    host.share(&name, true).unwrap();
    host.sync_fails.set(Some("couldn't write .zshrc"));
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    press(&mut screen, &host, KeyCode::Char('d'));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert!(drawn(&mut screen).contains("couldn't write .zshrc"));
}

#[test]
fn delete_asks_first() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    press(&mut screen, &host, KeyCode::Char('d'));
    assert!(matches!(screen.mode, Mode::ConfirmDelete(..)));
    press(&mut screen, &host, KeyCode::Char('n'));
    assert!(
        host.keynook
            .value(&KeyName::new("OPENAI_API_KEY").unwrap())
            .unwrap()
            .is_some()
    );
    press(&mut screen, &host, KeyCode::Char('d'));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert!(
        host.keynook
            .value(&KeyName::new("OPENAI_API_KEY").unwrap())
            .unwrap()
            .is_none()
    );
}

#[test]
fn fits_a_narrow_terminal() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    for line in render(&mut screen, 30, 8) {
        assert!(text(&line).chars().count() <= 30, "{}", text(&line));
    }
    assert_eq!(render(&mut screen, 30, 8).len(), 8);
}

fn empty_host(home: &Path, project: bool) -> TestHost {
    let root = home.join("app");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(".env.example"), "OPENAI_API_KEY=\n").unwrap();
    let host = TestHost {
        keynook: Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(MemoryStore::with(&[])),
            store_name: "test store",
        },
        project: project.then(|| Project::find(&root)),
        copied: Cell::new(0),
        backups: Default::default(),
        offer: Default::default(),
        asked: Default::default(),
        progress: Default::default(),
        news: Default::default(),
        automatic: Automatic::Switch(true).into(),
        sync_fails: Cell::new(None),
    };
    host.keynook.mark_welcomed().unwrap();
    host
}

#[test]
fn with_no_keys_it_says_how_to_add_the_first() {
    for in_project in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let host = empty_host(home.path(), in_project);
        let mut screen = Screen::new(&host);
        let shown = drawn(&mut screen);
        assert!(
            shown.contains("You keep no keys yet. Press a to add your first"),
            "{shown}"
        );
        assert!(shown.contains("keynook scan"), "{shown}");
        assert_eq!(
            shown.contains("OPENAI_API_KEY"),
            in_project,
            "a project's missing key is listed above it: {shown}"
        );
        type_text(&mut screen, &host, "/zzz");
        let searched = drawn(&mut screen);
        assert!(!searched.contains("no keys yet"), "{searched}");
        assert!(searched.contains("No key matches zzz."), "{searched}");
    }
}

#[test]
fn the_first_open_greets_in_the_centred_panel_once() {
    let home = tempfile::tempdir().unwrap();
    let host = new_host(home.path());
    let mut screen = Screen::new(&host);
    assert!(matches!(screen.mode, Mode::Welcome { selected: 0 }));
    let lines = render(&mut screen, 100, 24);
    let shown = lines.iter().map(text).collect::<Vec<_>>().join("\n");
    assert!(shown.contains("Welcome to Keynook"), "{shown}");
    assert!(shown.contains("keynook run"), "{shown}");
    let top: Vec<char> = lines
        .iter()
        .map(text)
        .find(|l| l.contains('╭'))
        .unwrap()
        .chars()
        .collect();
    let left = top.iter().position(|&c| c == '╭').unwrap();
    let right = 100 - 1 - top.iter().position(|&c| c == '╮').unwrap();
    assert!(left.abs_diff(right) <= 1, "centred: {left} and {right}");

    // Setting up agents stays in the welcome and says it's done.
    press(&mut screen, &host, KeyCode::Down);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::Welcome { selected: 1 }));
    assert!(drawn(&mut screen).contains("done for Claude Code"));

    // Adding a key goes to the same panel as a.
    press(&mut screen, &host, KeyCode::Up);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(drawn(&mut screen).contains("New key"));

    // Opening again goes straight to the list.
    let again = Screen::new(&host);
    assert_eq!(again.mode, Mode::Browse);
}

#[test]
fn w_shares_the_selected_key_after_a_panel_and_again_stops() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    let row = |screen: &mut Screen| {
        drawn(screen)
            .lines()
            .find(|l| l.contains("STRIPE_KEY"))
            .unwrap()
            .trim_end()
            .to_owned()
    };
    assert!(row(&mut screen).ends_with("private"));
    assert!(
        drawn(&mut screen).contains("w share"),
        "the footer offers w"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share STRIPE_KEY"), "{shown}");
    assert!(shown.contains("private → shared"), "{shown}");
    assert!(shown.contains("coding agents included"), "{shown}");
    press(&mut screen, &host, KeyCode::Esc);
    assert!(
        host.keynook.shared_keys().load().is_empty(),
        "escape shares nothing"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert!(row(&mut screen).ends_with("shared"));
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("w unshare"),
        "the footer says what w does now: {shown}"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    assert!(drawn(&mut screen).contains("Stop sharing STRIPE_KEY"));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert!(row(&mut screen).ends_with("private"));
}

#[test]
fn deleting_or_renaming_a_shared_key_keeps_the_list_true() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let shared = host.keynook.shared_keys();
    let stripe = KeyName::new("STRIPE_KEY").unwrap();
    shared.save(&[stripe.clone()].into()).unwrap();
    let renamed = KeyName::new("STRIPE_TEST_KEY").unwrap();
    host.keynook.rename(&stripe, &renamed).unwrap();
    assert_eq!(shared.load(), [renamed.clone()].into());
    host.keynook.remove(&renamed).unwrap();
    assert!(shared.load().is_empty());
}

#[test]
fn the_footer_keeps_more_and_quit_on_a_narrow_terminal() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    for width in [MIN_WIDTH, 80, 100] {
        let lines = render(&mut screen, width, 20);
        let footer = lines
            .iter()
            .map(text)
            .rfind(|l| l.contains("q quit"))
            .unwrap();
        assert!(
            footer.trim_end().ends_with("? more  q quit"),
            "{width}: {footer}"
        );
        assert!(footer.contains("enter copy"), "{width}: {footer}");
        if width >= 80 {
            assert!(footer.contains("w share"), "{width}: {footer}");
        }
        assert!(footer.chars().count() <= width, "{width}: {footer}");
    }
}

/// Opens the New key panel and types `name` and a value, ready to save.
fn type_new_key(screen: &mut Screen, host: &TestHost, name: &str) {
    press(screen, host, KeyCode::Char('a'));
    for c in name.chars() {
        press(screen, host, KeyCode::Char(c));
    }
    press(screen, host, KeyCode::Enter);
    for c in "value-123456".chars() {
        press(screen, host, KeyCode::Char(c));
    }
}

#[test]
fn a_new_key_is_shared_as_it_is_saved() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    type_new_key(&mut screen, &host, "NEW_KEY");
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share       shared   private"), "{shown}");
    assert_eq!(
        tone_in(&mut screen, "Share  ", "shared"),
        Some(Tone::Accent)
    );
    assert!(
        shown.contains("Every new terminal and app gets it."),
        "{shown}"
    );
    assert!(shown.contains("tab private"), "{shown}");
    press(&mut screen, &host, KeyCode::Enter);
    let name = KeyName::new("NEW_KEY").unwrap();
    assert!(host.keynook.value(&name).unwrap().is_some());
    assert!(host.keynook.shared_keys().load().contains(&name));
}

#[test]
fn tab_keeps_a_new_key_private() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    type_new_key(&mut screen, &host, "NEW_KEY");
    press(&mut screen, &host, KeyCode::Tab);
    let shown = drawn(&mut screen);
    assert!(shown.contains("Only keynook run hands it out."), "{shown}");
    assert_eq!(
        tone_in(&mut screen, "Share  ", "private"),
        Some(Tone::Plain)
    );
    press(&mut screen, &host, KeyCode::Enter);
    let name = KeyName::new("NEW_KEY").unwrap();
    assert!(host.keynook.value(&name).unwrap().is_some());
    assert!(!host.keynook.shared_keys().load().contains(&name));
}

#[test]
fn new_key_on_your_keys_offers_no_profiles() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("New key") && shown.contains("your keys"),
        "{shown}"
    );
    assert!(
        chips(&mut screen).is_empty(),
        "profiles are on their page: {shown}"
    );
    // Tab and shift-tab only switch between shared and private.
    assert_eq!(
        tone_in(&mut screen, "Share  ", "shared"),
        Some(Tone::Accent)
    );
    press(&mut screen, &host, KeyCode::Tab);
    press(&mut screen, &host, KeyCode::Tab);
    assert_eq!(
        tone_in(&mut screen, "Share  ", "shared"),
        Some(Tone::Accent)
    );
    press(&mut screen, &host, KeyCode::BackTab);
    assert_eq!(tone_in(&mut screen, "Share  ", "shared"), Some(Tone::Dim));
    assert_eq!(
        tone_in(&mut screen, "Share  ", "private"),
        Some(Tone::Plain)
    );
}

#[test]
fn profile_values_stay_on_the_profiles_page() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let project = host.project.clone().unwrap();
    let token = KeyName::new("GH_TOKEN").unwrap();
    host.keynook
        .add_to_environment(
            &project,
            &EnvName::new("dev").unwrap(),
            &token,
            &SecretValue::new("dev-token-1").unwrap(),
            false,
        )
        .unwrap();
    let mut screen = Screen::new(&host);
    let lines = render(&mut screen, 100, 24);
    let header = &lines[1];
    assert!(
        header
            .iter()
            .any(|s| s.tone == Tone::Chip && s.text == " dev "),
        "the header names the default profile as a chip: {}",
        text(header)
    );
    assert!(
        text(header).ends_with("profiles  dev     "),
        "{}",
        text(header)
    );
    let shown = drawn(&mut screen);
    assert!(
        !shown.contains("GH_TOKEN"),
        "profile keys stay on the Profiles page: {shown}"
    );
    press(&mut screen, &host, KeyCode::Char('p'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("GH_TOKEN"), "{shown}");
    assert!(
        !shown.contains("dev-token-1"),
        "values stay hidden: {shown}"
    );
}

/// Moves to the first row `wanted` takes, from the top.
fn select_row(screen: &mut Screen, host: &TestHost, wanted: impl Fn(&Row) -> bool) {
    press(screen, host, KeyCode::Home);
    for _ in 0..40 {
        if screen.selected_row().is_some_and(&wanted) {
            return;
        }
        press(screen, host, KeyCode::Down);
    }
    panic!("no such row: {:?}", screen.rows);
}

fn is_profile(row: &Row, project: &str, profile: &str) -> bool {
    matches!(row, Row::Profile { place, .. }
        if place.project.name() == project && place.profile.as_str() == profile)
}

#[test]
fn p_shows_every_project_with_its_profiles_and_keys() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let project = host.project.clone().unwrap();
    let profile = |name: &str| EnvName::new(name).unwrap();
    let key = |name: &str| KeyName::new(name).unwrap();
    let value = |text: &str| SecretValue::new(text).unwrap();
    for (name, text) in [("dev", "dev-token-1"), ("prod", "prod-token-1")] {
        host.keynook
            .add_to_environment(
                &project,
                &profile(name),
                &key("GH_TOKEN"),
                &value(text),
                false,
            )
            .unwrap();
    }
    // Another project with a profile; one without any stays off the page.
    let blog = Project::find(&home.path().join("blog"));
    host.keynook
        .add_to_environment(
            &blog,
            &profile("qa"),
            &key("BLOG_KEY"),
            &value("blog-secret-9"),
            false,
        )
        .unwrap();
    let quiet = Project::find(&home.path().join("quiet"));
    host.keynook.set_shell(&quiet, true).unwrap();
    let mut screen = Screen::new(&host);

    // The whole view turns into the profiles: each project, its profiles, their keys.
    press(&mut screen, &host, KeyCode::Char('p'));
    assert_eq!(screen.page, Page::Profiles);
    let shown = drawn(&mut screen);
    // Below the page bar, which names the default.
    let list: String = shown.lines().skip(2).collect::<Vec<_>>().join("\n");
    let at = |text: &str| {
        list.find(text)
            .unwrap_or_else(|| panic!("{text} isn't shown: {shown}"))
    };
    let order = ["app", "dev", "GH_TOKEN", "prod", "blog", "qa", "BLOG_KEY"];
    assert!(
        order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "the project here first, then the others: {shown}"
    );
    assert!(!shown.contains("quiet"), "{shown}");
    assert!(
        !shown.contains("in use"),
        "every profile is in use: {shown}"
    );
    assert!(shown.contains("ready   1 value"), "{shown}");
    assert_eq!(chips(&mut screen), ["dev"], "only the default is a chip");
    assert!(shown.contains("a add key  r rename  d delete"), "{shown}");
    assert!(
        !shown.contains("make default"),
        "dev is the default already: {shown}"
    );
    for hidden in ["token-1", "blog-secret"] {
        assert!(!shown.contains(hidden), "values stay hidden: {shown}");
    }
    assert!(
        screen
            .selected_row()
            .is_some_and(|row| is_profile(row, "app", "dev")),
        "opens on the default profile"
    );

    // Enter on prod makes it the default.
    select_row(&mut screen, &host, |row| is_profile(row, "app", "prod"));
    assert!(drawn(&mut screen).contains("enter make default"));
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(
        host.keynook.plan(&project).unwrap().environment,
        Some(profile("prod"))
    );
    let shown = drawn(&mut screen);
    assert!(shown.contains("prod is app's default now"), "{shown}");
    assert_eq!(chips(&mut screen), ["prod"]);

    // a adds a value to the selected profile; tab and shift-tab pick another of the
    // project's profiles, and never share it or keep it as your own key.
    press(&mut screen, &host, KeyCode::Char('a'));
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("New key") && shown.contains("app  │"),
        "{shown}"
    );
    assert!(shown.contains("Goes in app's prod profile."), "{shown}");
    assert_eq!(chips(&mut screen), ["prod"], "prod is picked");
    assert!(shown.contains(" dev   prod "), "both are offered: {shown}");
    type_text(&mut screen, &host, "new_key");
    press(&mut screen, &host, KeyCode::Tab);
    assert_eq!(chips(&mut screen), ["dev"]);
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "new-value-1");
    press(&mut screen, &host, KeyCode::BackTab);
    assert_eq!(chips(&mut screen), ["prod"]);
    press(&mut screen, &host, KeyCode::Tab);
    press(&mut screen, &host, KeyCode::Tab);
    press(&mut screen, &host, KeyCode::Enter);
    let stored = |name: &str| {
        host.keynook
            .environment_value(&project, &profile("prod"), &key(name))
            .unwrap()
            .map(|v| v.exposed().to_owned())
    };
    assert_eq!(stored("NEW_KEY").as_deref(), Some("new-value-1"));
    assert!(host.keynook.value(&key("NEW_KEY")).unwrap().is_none());
    assert!(matches!(
        screen.selected_row(),
        Some(Row::ProfileKey { name, .. }) if name.as_str() == "NEW_KEY"
    ));

    // e changes it; d deletes it once the person says yes.
    press(&mut screen, &host, KeyCode::Char('e'));
    type_text(&mut screen, &host, "changed-2");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(stored("NEW_KEY").as_deref(), Some("changed-2"));
    // r renames it, keeping its value.
    press(&mut screen, &host, KeyCode::Char('r'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Rename NEW_KEY"), "{shown}");
    assert!(shown.contains("Renames it in prod only."), "{shown}");
    type_text(&mut screen, &host, "renamed");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(stored("NEW_KEY"), None);
    assert_eq!(stored("RENAMED").as_deref(), Some("changed-2"));
    press(&mut screen, &host, KeyCode::Char('d'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Delete RENAMED"), "{shown}");
    assert!(shown.contains("Your own key stays."), "{shown}");
    press(&mut screen, &host, KeyCode::Char('y'));
    assert_eq!(stored("RENAMED"), None);

    // Another project's value copies too.
    select_row(
        &mut screen,
        &host,
        |row| matches!(row, Row::ProfileKey { name, .. } if name.as_str() == "BLOG_KEY"),
    );
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(host.copied.get(), 1);

    // n makes a profile in the selected row's project.
    press(&mut screen, &host, KeyCode::Char('n'));
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("New profile") && shown.contains("blog  │"),
        "{shown}"
    );
    assert_eq!(chips(&mut screen), Vec::<String>::new(), "none is picked");
    assert!(shown.contains("Has          qa "), "{shown}");
    type_text(&mut screen, &host, "Staging");
    press(&mut screen, &host, KeyCode::Enter);
    assert!(
        host.keynook
            .projects()
            .load(&blog)
            .unwrap()
            .environments
            .contains(&profile("staging"))
    );
    assert!(
        screen
            .selected_row()
            .is_some_and(|row| is_profile(row, "blog", "staging"))
    );
    assert!(drawn(&mut screen).contains("empty: press a to add its first value"));

    // r on a profile renames it; the project's values go with it.
    select_row(&mut screen, &host, |row| is_profile(row, "blog", "qa"));
    press(&mut screen, &host, KeyCode::Char('r'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Rename qa"), "{shown}");
    assert!(shown.contains("Its values move with it."), "{shown}");
    type_text(&mut screen, &host, "Beta");
    press(&mut screen, &host, KeyCode::Enter);
    let blog_profiles = host.keynook.projects().load(&blog).unwrap();
    assert!(blog_profiles.environments.contains(&profile("beta")));
    assert!(!blog_profiles.environments.contains(&profile("qa")));
    assert!(
        host.keynook
            .environment_value(&blog, &profile("beta"), &key("BLOG_KEY"))
            .unwrap()
            .is_some()
    );
    assert!(
        screen
            .selected_row()
            .is_some_and(|row| is_profile(row, "blog", "beta"))
    );

    // tab shows every value on the page, and the header says so.
    press(&mut screen, &host, KeyCode::Tab);
    let shown = drawn(&mut screen);
    assert!(shown.contains("values showing"), "{shown}");
    assert!(
        shown.contains("prod-token-1") && shown.contains("blog-secret-9"),
        "{shown}"
    );
    press(&mut screen, &host, KeyCode::Tab);
    assert!(!drawn(&mut screen).contains("prod-token-1"));

    // d on a profile asks, then deletes it and its values; your own keys stay.
    select_row(&mut screen, &host, |row| is_profile(row, "app", "dev"));
    press(&mut screen, &host, KeyCode::Char('d'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Delete dev"), "{shown}");
    assert!(
        shown.contains("Its 1 value can't be recovered. Your own keys stay."),
        "{shown}"
    );
    press(&mut screen, &host, KeyCode::Char('y'));
    assert!(
        host.keynook
            .environment_value(&project, &profile("dev"), &key("GH_TOKEN"))
            .unwrap()
            .is_none()
    );
    assert!(
        host.keynook
            .value(&key("OPENAI_API_KEY"))
            .unwrap()
            .is_some()
    );
    assert!(!screen.rows.iter().any(|row| is_profile(row, "app", "dev")));

    // p, or esc, goes back to the keys.
    press(&mut screen, &host, KeyCode::Char('p'));
    assert_eq!(screen.page, Page::Keys);
    assert!(drawn(&mut screen).contains("OPENAI_API_KEY"));
    press(&mut screen, &host, KeyCode::Char('p'));
    press(&mut screen, &host, KeyCode::Esc);
    assert_eq!(screen.page, Page::Keys);
    assert!(!screen.quit);
}

#[test]
fn settings_offer_project_shells_updates_and_uninstall() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('s'));
    let shown = drawn(&mut screen);
    for row in [
        "Shells in this project load its keys",
        "Check for a newer version",
        "Back up every key",
        "Uninstall Keynook",
    ] {
        assert!(shown.contains(row), "{row}: {shown}");
    }
    for row in ["Ask before", "approval", "One approval lasts"] {
        assert!(!shown.contains(row), "{row}: {shown}");
    }
    for _ in 0..2 {
        press(&mut screen, &host, KeyCode::Down);
    }
    press(&mut screen, &host, KeyCode::Enter);
    let project = host.project.clone().unwrap();
    assert!(host.keynook.projects().load(&project).unwrap().shell);
    for _ in 0..4 {
        press(&mut screen, &host, KeyCode::Down);
    }
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::ConfirmUninstall));
    press(&mut screen, &host, KeyCode::Esc);
    assert!(!screen.quit, "esc keeps Keynook");
}

#[test]
fn a_newer_version_is_offered_in_a_panel_that_updates_puts_off_or_skips() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let open = || {
        host.offer.replace(Some(offer()));
        host.asked.borrow_mut().clear();
        Screen::new(&host)
    };
    let mut screen = open();
    for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (100, 30)] {
        let shown = render(&mut screen, width, height)
            .iter()
            .map(text)
            .collect::<Vec<_>>()
            .join("\n");
        for part in [
            "Keynook 9.1.0 is out",
            "you have 9.0.0",
            "Profiles, and quieter panels.",
            "• Profiles give each project its own dev, qa and",
            "  prod values, served as .env files.",
            "• The third change.",
            "Homebrew installs it, then Keynook opens again.",
            "u update",
            "n all notes",
            "s skip it",
            "l later",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
    }
    // A key that means nothing here, enter included, leaves it open.
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(screen.shake, SHAKE_FRAMES);
    press(&mut screen, &host, KeyCode::Char('n'));
    assert!(
        matches!(screen.mode, Mode::Update(_)),
        "reading on keeps it"
    );
    press(&mut screen, &host, KeyCode::Char('u'));
    assert!(screen.quit, "it updates once the view has closed");
    assert_eq!(*host.asked.borrow(), ["new 9.1.0", "update"]);

    for (code, asked) in [
        (KeyCode::Char('l'), "later 9.1.0"),
        (KeyCode::Esc, "later 9.1.0"),
        (KeyCode::Char('s'), "skip 9.1.0"),
    ] {
        let mut screen = open();
        press(&mut screen, &host, code);
        assert_eq!((&screen.mode, screen.quit), (&Mode::Browse, false));
        assert_eq!(*host.asked.borrow(), [asked]);
        screen.idle(&host);
        assert_eq!(screen.mode, Mode::Browse, "and stays quiet");
    }
}

#[test]
fn an_update_in_the_view_shows_how_far_it_is_and_can_be_stopped_while_it_downloads() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let open = || {
        host.offer.replace(Some(offer()));
        host.asked.borrow_mut().clear();
        host.progress.replace(Some(Progress::Downloading(None)));
        let mut screen = Screen::new(&host);
        press(&mut screen, &host, KeyCode::Char('u'));
        screen
    };
    let mut screen = open();
    assert!(!screen.quit);
    assert!(drawn(&mut screen).contains("Downloading. Keynook"));
    host.progress.replace(Some(Progress::Downloading(Some(62))));
    screen.idle(&host);
    let shown = drawn(&mut screen);
    for part in [
        "Updating Keynook",
        "9.0.0 → 9.1.0",
        "━──",
        "Downloading, 62%. Keynook then opens again.",
        "esc cancel",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    press(&mut screen, &host, KeyCode::Esc);
    assert!(matches!(screen.mode, Mode::Update(_)), "on offer again");
    assert_eq!(*host.asked.borrow(), ["update", "stop"]);

    // Ctrl-c stops it too, rather than leave it running behind the list.
    let mut screen = open();
    screen.handle(
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        &host,
    );
    assert_eq!(*host.asked.borrow(), ["update", "stop"]);

    // Past the download there is nothing to stop.
    let mut screen = open();
    host.progress.replace(Some(Progress::Installing));
    screen.idle(&host);
    assert!(!drawn(&mut screen).contains("esc cancel"));
    press(&mut screen, &host, KeyCode::Esc);
    assert_eq!(*host.asked.borrow(), ["update"]);
    host.progress.replace(Some(Progress::Done));
    screen.idle(&host);
    assert!(screen.quit, "the new version opens");

    let mut screen = open();
    let error = KeynookError::new("The folder isn't writable.");
    host.progress.replace(Some(Progress::Failed(error)));
    screen.idle(&host);
    assert_eq!((&screen.mode, screen.quit), (&Mode::Browse, false));
    assert!(drawn(&mut screen).contains("The folder isn't writable."));
}

#[test]
fn what_is_new_shows_before_an_offer_and_fits_the_smallest_window() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    host.offer.replace(Some(offer()));
    host.news.replace(Some(News {
        version: "9.0.0".into(),
        from: "8.2.0".into(),
        notes: ReleaseNotes {
            action: Some("Run keynook setup again.".into()),
            ..notes()
        },
    }));
    let mut screen = Screen::new(&host);
    for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (100, 30)] {
        let lines = render(&mut screen, width, height);
        assert_eq!(lines.len(), height);
        let shown = lines.iter().map(text).collect::<Vec<_>>().join("\n");
        for part in [
            "What's new in Keynook 9.0.0",
            "you had 8.2.0",
            "Action needed: Run keynook setup again.",
            "• The fourth change.",
            "n all notes",
            "enter continue",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
    }
    press(&mut screen, &host, KeyCode::Char('n'));
    assert_eq!(*host.asked.borrow(), ["new 9.0.0"]);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::Update(_)), "then the offer");
}

#[test]
fn a_version_that_comes_out_meanwhile_waits_until_no_panel_is_open() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    host.offer.replace(Some(offer()));
    press(&mut screen, &host, KeyCode::Char('a'));
    screen.idle(&host);
    assert!(matches!(screen.mode, Mode::Prompt { .. }));
    press(&mut screen, &host, KeyCode::Esc);
    screen.idle(&host);
    assert!(matches!(screen.mode, Mode::Update(_)));
}

#[test]
fn a_copy_keynook_cannot_update_is_not_offered_the_key() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    host.offer.replace(Some(Offer {
        note: Some("Run: sudo pacman -Syu (or paru, or yay)".into()),
        can_update: false,
        ..offer()
    }));
    let mut screen = Screen::new(&host);
    let shown = drawn(&mut screen);
    assert!(shown.contains("sudo pacman -Syu"), "{shown}");
    assert!(!shown.contains("u update"), "{shown}");
    press(&mut screen, &host, KeyCode::Char('u'));
    assert!(!screen.quit);
    assert!(host.asked.borrow().is_empty());
}

#[test]
fn settings_turn_automatic_updates_on_and_off_and_check_for_one() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('s'));
    for _ in 0..3 {
        press(&mut screen, &host, KeyCode::Down);
    }
    let row = |screen: &mut Screen| {
        drawn(screen)
            .lines()
            .find(|line| line.contains("Update automatically"))
            .unwrap()
            .to_owned()
    };
    assert!(row(&mut screen).contains("● on"), "on unless turned off");
    press(&mut screen, &host, KeyCode::Enter);
    assert!(row(&mut screen).contains("○ off"));
    assert_eq!(*host.automatic.borrow(), Automatic::Switch(false));

    // A copy its package manager updates says so instead.
    host.automatic.replace(Automatic::Unavailable {
        value: "with APT".into(),
        reason: "APT updates this copy.".into(),
    });
    screen.reload(&host);
    assert!(row(&mut screen).contains("with APT"));
    press(&mut screen, &host, KeyCode::Enter);
    assert!(drawn(&mut screen).contains("APT updates this copy."));

    press(&mut screen, &host, KeyCode::Down);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::Update(_)));
}

#[test]
fn the_view_spans_the_window_and_asks_for_room_when_it_is_too_small() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    for (width, height) in [(MIN_WIDTH, MIN_HEIGHT), (160, 40)] {
        let lines: Vec<String> = render(&mut screen, width, height)
            .iter()
            .map(text)
            .collect();
        assert_eq!(lines.len(), height);
        assert!(lines.iter().all(|l| l.chars().count() <= width));
        let footer = lines.iter().rfind(|l| l.contains("q quit")).unwrap();
        assert!(footer.ends_with("q quit    "), "{width}: {footer:?}");
        assert!(
            lines[1].starts_with("    app   Profiles   Settings"),
            "{:?}",
            lines[1]
        );
    }
    let small = render(&mut screen, MIN_WIDTH - 1, 30);
    assert!(text(&small[0]).starts_with("Make the window at least 72 by 18"));
    assert!(!small.iter().map(text).any(|l| l.contains("OPENAI_API_KEY")));
}

#[test]
fn panels_share_the_lists_rail_and_deleting_ones_are_red() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    let tones = |screen: &mut Screen, text_in: &str| -> Vec<Tone> {
        render(screen, 100, 30)
            .into_iter()
            .find(|line| text(line).contains(text_in))
            .unwrap_or_else(|| panic!("{text_in} isn't drawn"))
            .iter()
            .map(|s| s.tone)
            .collect()
    };
    select(&mut screen, &host, "STRIPE_KEY");
    press(&mut screen, &host, KeyCode::Char('d'));
    assert!(tones(&mut screen, "Delete STRIPE_KEY").contains(&Tone::Danger));
    let row = tones(&mut screen, "▌ STRIPE_KEY");
    assert!(
        row.contains(&Tone::Error) && row.contains(&Tone::Danger),
        "a red rail"
    );
    press(&mut screen, &host, KeyCode::Esc);
    press(&mut screen, &host, KeyCode::Char('e'));
    let title = tones(&mut screen, "Edit STRIPE_KEY");
    assert!(title.contains(&Tone::Selected) && !title.contains(&Tone::Danger));
    assert!(
        tones(&mut screen, "▌ New").contains(&Tone::Accent),
        "the field typed in has the rail"
    );
    press(&mut screen, &host, KeyCode::Esc);
    // Settings: the chosen row has the rail, and on and off carry symbols.
    press(&mut screen, &host, KeyCode::Char('s'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("▌ Hide values in command output"), "{shown}");
    assert!(shown.contains("● on"), "{shown}");
    assert!(tones(&mut screen, "Hide values in command").contains(&Tone::Selected));
    // Uninstalling is red, rail included, whether or not it's chosen.
    assert!(tones(&mut screen, "Uninstall Keynook").contains(&Tone::Error));
    for _ in 0..SETTINGS_ROWS {
        press(&mut screen, &host, KeyCode::Down);
    }
    let row = tones(&mut screen, "▌ Uninstall Keynook");
    assert_eq!(row[..2], [Tone::Error, Tone::Danger], "{row:?}");
}

#[test]
fn the_selected_row_has_a_rail_an_accent_name_and_bright_details() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    let lines = render(&mut screen, 100, 24);
    let row = |name: &str| {
        lines
            .iter()
            .rfind(|line| text(line).contains(name))
            .unwrap_or_else(|| panic!("{name} isn't drawn"))
            .clone()
    };
    let chosen = row("STRIPE_KEY");
    assert!(text(&chosen).contains('▌'));
    assert!(
        chosen
            .iter()
            .any(|s| s.tone == Tone::Selected && s.text.contains("STRIPE_KEY"))
    );
    assert!(chosen.iter().all(|s| s.tone != Tone::Dim), "{chosen:?}");
    let other = row("OPENAI_API_KEY");
    assert!(!text(&other).contains('▌'));
    assert!(
        other.iter().any(|s| s.tone == Tone::Dim),
        "the others stay dim"
    );
}

#[test]
fn settings_always_shows_on_the_bottom_line() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    for width in [80, 100, 120, 200] {
        let shown: Vec<String> = render(&mut screen, width, 30).iter().map(text).collect();
        let footer = shown.iter().rfind(|l| l.contains("q quit")).unwrap();
        assert!(footer.contains("s settings"), "{width}: {footer}");
    }
}

/// The column of the open panel's top-left corner, as drawn at `width`.
fn panel_left(screen: &mut Screen, width: usize) -> usize {
    render(screen, width, 30)
        .iter()
        .map(text)
        .find_map(|l| l.chars().position(|c| c == '╭'))
        .expect("a panel")
}

#[test]
fn a_yes_or_no_panel_takes_only_y_and_esc_and_shakes_at_anything_else() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    let stripe = KeyName::new("STRIPE_KEY").unwrap();
    select(&mut screen, &host, "STRIPE_KEY");
    press(&mut screen, &host, KeyCode::Char('d'));
    let still = panel_left(&mut screen, 100);
    for code in [KeyCode::Enter, KeyCode::Char('n'), KeyCode::Char(' ')] {
        press(&mut screen, &host, code);
        assert!(
            matches!(screen.mode, Mode::ConfirmDelete(..)),
            "{code:?} leaves the panel open"
        );
        assert_eq!(screen.shake, SHAKE_FRAMES, "{code:?} shakes it");
    }
    assert_ne!(panel_left(&mut screen, 100), still, "a shaking panel moves");
    screen.shake = 0;
    assert_eq!(panel_left(&mut screen, 100), still, "and comes back");
    press(&mut screen, &host, KeyCode::Esc);
    assert_eq!(screen.mode, Mode::Browse);
    assert!(
        host.keynook.value(&stripe).unwrap().is_some(),
        "esc keeps it"
    );

    press(&mut screen, &host, KeyCode::Char('w'));
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::ConfirmShare { .. }));
    assert!(!host.keynook.shared_keys().load().contains(&stripe));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert_eq!(screen.mode, Mode::Browse);
    assert!(host.keynook.shared_keys().load().contains(&stripe));
    assert_eq!(screen.shake, 0);
}

#[test]
fn tab_keeps_the_new_key_panel_still_with_esc_on_its_right() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    type_text(&mut screen, &host, "NEW_KEY");
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "value-123456");
    let frame = |screen: &mut Screen| -> (String, String) {
        let lines: Vec<String> = render(screen, 100, 30).iter().map(text).collect();
        let top = lines.iter().find(|l| l.contains('╭')).unwrap().clone();
        let keys = lines
            .iter()
            .find(|l| l.contains("enter save"))
            .unwrap()
            .clone();
        (top, keys)
    };
    let (before, keys) = frame(&mut screen);
    press(&mut screen, &host, KeyCode::Tab);
    let (after, _) = frame(&mut screen);
    assert_eq!(before, after, "tab doesn't move or resize the panel");
    // What goes ahead on the left, esc on the right, two columns in from each edge.
    let chars: Vec<char> = keys.chars().collect();
    let left_edge = chars.iter().position(|&c| c == '│').unwrap();
    let right_edge = chars.iter().rposition(|&c| c == '│').unwrap();
    let inside: String = chars[left_edge + 1..right_edge].iter().collect();
    assert!(inside.starts_with("  enter save"), "{inside:?}");
    assert!(inside.ends_with("esc cancel  "), "{inside:?}");
}

#[test]
fn the_bottom_line_groups_the_selected_keys_actions_apart_from_the_rest() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    let shown: Vec<String> = render(&mut screen, 160, 30).iter().map(text).collect();
    let footer = shown.iter().rfind(|l| l.contains("q quit")).unwrap();
    for hint in [
        "enter copy",
        "e edit",
        "r rename",
        "d delete",
        "w share",
        "tab show values",
        "a add",
        "p profiles",
        "s settings",
        "? more",
        "q quit",
    ] {
        assert!(footer.contains(hint), "{hint} in {footer}");
    }
    // The key's actions on the left, then a gap, then the rest at the right edge.
    assert!(footer.starts_with("    enter copy"), "{footer:?}");
    let gap = footer.find("w share").unwrap() + "w share".len();
    assert!(footer[gap..].starts_with("     "), "{footer}");
    assert!(footer.ends_with("q quit    "), "{footer:?}");
    // A rule sits above it, across the window.
    let rule = &shown[shown.len() - 3];
    assert!(rule.trim().chars().all(|c| c == '─') && rule.chars().count() == 158);
}

#[test]
fn a_value_that_cant_be_read_shows_so_and_the_others_still_show() {
    let home = tempfile::tempdir().unwrap();
    let mut host = host(home.path());
    let store = MemoryStore::with(&[
        ("OPENAI_API_KEY", VALUE),
        ("STRIPE_KEY", "rk_test_1234567890"),
    ]);
    store.unreadable.lock().unwrap().insert("STRIPE_KEY".into());
    host.keynook.store = Arc::new(store);
    let mut screen = Screen::new(&host);
    let lines: Vec<String> = render(&mut screen, 120, 30).iter().map(text).collect();
    let row = |name: &str| {
        lines
            .iter()
            .find(|line| line.contains(name))
            .unwrap_or_else(|| panic!("no row for {name}: {lines:#?}"))
            .clone()
    };
    assert!(
        row("STRIPE_KEY").contains("can't read"),
        "{}",
        row("STRIPE_KEY")
    );
    assert!(
        !row("OPENAI_API_KEY").contains("can't read"),
        "{}",
        row("OPENAI_API_KEY")
    );
}

#[test]
fn a_long_value_shortens_in_the_middle_and_keeps_its_row_whole() {
    let home = tempfile::tempdir().unwrap();
    let mut host = host(home.path());
    let long = format!("sk-ant-start-{}-theend", "x".repeat(150));
    host.keynook.store = Arc::new(MemoryStore::with(&[("OPENAI_API_KEY", long.as_str())]));
    let file = host.keynook.shared_keys();
    let mut keys = file.load();
    keys.insert(KeyName::new("OPENAI_API_KEY").unwrap());
    file.save(&keys).unwrap();
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Tab);
    // Across the whole terminal, and in the card on a wide one.
    for (width, height) in [(100, 24), (140, 34)] {
        let lines = render(&mut screen, width, height);
        let row = lines
            .iter()
            .map(text)
            .find(|line| line.contains("OPENAI_API_KEY") && line.contains("sk-ant-start"))
            .unwrap_or_else(|| panic!("no value row at {width} columns"));
        assert!(row.chars().count() <= width, "{row}");
        assert!(
            row.contains('…') && row.contains("theend"),
            "the value's end shows: {row}"
        );
        assert!(
            row.trim_end().ends_with("shared"),
            "what follows the value stays: {row}"
        );
    }
}

#[test]
fn a_rename_starts_empty_and_waits_for_a_name() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    press(&mut screen, &host, KeyCode::Char('r'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("From        STRIPE_KEY"), "{shown}");
    assert!(
        shown.contains("▌ To          ▏"),
        "To starts empty: {shown}"
    );
    press(&mut screen, &host, KeyCode::Enter);
    assert!(
        matches!(screen.mode, Mode::Prompt { .. }),
        "nothing typed keeps it open"
    );
    assert_eq!(screen.shake, SHAKE_FRAMES);
    type_text(&mut screen, &host, "card_key");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(screen.mode, Mode::Browse);
    assert!(
        host.keynook
            .value(&KeyName::new("CARD_KEY").unwrap())
            .unwrap()
            .is_some()
    );
}

#[test]
fn the_page_bar_moves_with_the_arrows_and_esc_comes_back() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    for (key, page) in [
        (KeyCode::Right, Page::Profiles),
        (KeyCode::Right, Page::Settings),
        (KeyCode::Right, Page::Keys),
        (KeyCode::Left, Page::Settings),
    ] {
        press(&mut screen, &host, key);
        assert_eq!(screen.page, page);
    }
    let bar = text(&render(&mut screen, 100, 24)[1]);
    assert!(bar.starts_with("    app   Profiles   Settings"), "{bar}");
    assert_eq!(
        tone_of(&mut screen, "Settings"),
        Some(Tone::Selected),
        "the page on show is bright"
    );
    assert_eq!(tone_of(&mut screen, "app"), Some(Tone::Dim));
    press(&mut screen, &host, KeyCode::Esc);
    assert_eq!(screen.page, Page::Keys);
    press(&mut screen, &host, KeyCode::Esc);
    assert!(!screen.quit, "esc never quits");
    press(&mut screen, &host, KeyCode::Char('q'));
    assert!(screen.quit);
}

#[test]
fn question_mark_lists_every_key_in_a_panel() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('?'));
    assert_eq!(screen.mode, Mode::Help);
    let shown = drawn(&mut screen);
    for line in [
        "[ ]           change the default profile",
        "enter         copy; add a missing key; make a profile the default",
        "esc close",
    ] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
    press(&mut screen, &host, KeyCode::Char('?'));
    assert_eq!(screen.mode, Mode::Browse);
    press(&mut screen, &host, KeyCode::Char('?'));
    press(&mut screen, &host, KeyCode::Char('q'));
    assert!(screen.quit, "q quits from the list of keys too");
}

#[test]
fn brackets_change_the_default_profile() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let project = host.project.clone().unwrap();
    for name in ["dev", "qa"] {
        host.keynook
            .add_to_environment(
                &project,
                &EnvName::new(name).unwrap(),
                &KeyName::new("GH_TOKEN").unwrap(),
                &SecretValue::new("token-123").unwrap(),
                false,
            )
            .unwrap();
    }
    let mut screen = Screen::new(&host);
    assert_eq!(chips(&mut screen), ["dev"]);
    let bar = text(&render(&mut screen, 100, 30)[1]);
    assert!(
        bar.ends_with("profiles  dev   qa     "),
        "every profile shows, the default as a chip: {bar}"
    );
    press(&mut screen, &host, KeyCode::Char(']'));
    assert_eq!(chips(&mut screen), ["qa"]);
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("qa is app's default now: plain keynook run and its shells get it"),
        "{shown}"
    );
    press(&mut screen, &host, KeyCode::Char('['));
    assert_eq!(
        host.keynook.plan(&project).unwrap().environment,
        Some(EnvName::new("dev").unwrap())
    );
}

#[test]
fn settings_say_the_version_and_back_up_in_a_panel() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path());
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('s'));
    let shown = drawn(&mut screen);
    let version = format!("you have {}", env!("CARGO_PKG_VERSION"));
    assert!(shown.contains(&version), "{shown}");
    for _ in 0..5 {
        press(&mut screen, &host, KeyCode::Down);
    }
    press(&mut screen, &host, KeyCode::Enter);
    assert!(!screen.quit, "the backup stays in the view");
    let shown = drawn(&mut screen);
    assert!(shown.contains("Back up every key"), "{shown}");
    assert!(shown.contains("▌ Passphrase"), "{shown}");
    // Too short: it stays, shakes and says why.
    type_text(&mut screen, &host, "short");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(screen.shake, SHAKE_FRAMES);
    assert!(drawn(&mut screen).contains("10 characters or more"));
    for _ in 0..5 {
        press(&mut screen, &host, KeyCode::Backspace);
    }
    type_text(&mut screen, &host, "Correct Horse 1");
    press(&mut screen, &host, KeyCode::Enter);
    let shown = drawn(&mut screen);
    assert!(shown.contains("▌ Again"), "{shown}");
    assert!(!shown.contains("Correct Horse"), "never drawn: {shown}");
    // Typed differently: back to the start.
    type_text(&mut screen, &host, "Correct Horse 2");
    press(&mut screen, &host, KeyCode::Enter);
    assert!(drawn(&mut screen).contains("They don't match"));
    assert!(host.backups.borrow().is_empty());
    type_text(&mut screen, &host, "Correct Horse 1");
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "Correct Horse 1");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(screen.mode, Mode::Browse);
    assert_eq!(*host.backups.borrow(), ["Correct Horse 1"]);
    assert!(drawn(&mut screen).contains("Saved 3 keys"));
}
