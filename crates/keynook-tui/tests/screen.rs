//! Drives the full-screen view through keys and reads what it would draw.

use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use keynook_core::approval::{Approval, FixedApprover};
use keynook_core::paths::KeynookEnvironment;
use keynook_core::project::Project;
use keynook_core::store::MemoryStore;
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};
use keynook_tui::{Host, Mode, Screen, Tone, render, text};

const VALUE: &str = "sk-live-abcdefghijklmnop";

struct TestHost {
    keynook: Keynook,
    project: Option<Project>,
    person_says_yes: bool,
    asked: Cell<usize>,
    copied: Cell<usize>,
}

impl Host for TestHost {
    fn keynook(&self) -> &Keynook {
        &self.keynook
    }
    fn project(&self) -> Option<Project> {
        self.project.clone()
    }
    fn confirm_person(&self, _: &str) -> Result<(), KeynookError> {
        self.asked.set(self.asked.get() + 1);
        if self.person_says_yes {
            Ok(())
        } else {
            Err(KeynookError::new("Not approved."))
        }
    }
    fn copy(&self, _: &SecretValue, _: u64) -> Result<(), KeynookError> {
        self.copied.set(self.copied.get() + 1);
        Ok(())
    }
    fn set_up_agents(&self) -> Result<String, KeynookError> {
        Ok("done for Claude Code".into())
    }
    fn share(&self, name: &KeyName, on: bool) -> Result<String, KeynookError> {
        self.confirm_person("share")?;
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

fn host(home: &Path, yes: bool) -> TestHost {
    let host = new_host(home, yes);
    host.keynook.mark_welcomed().unwrap();
    host
}

/// Approval starts off; these tests turn it on, as a person who wants asking does.
fn approval_on(host: &TestHost) {
    let mut settings = host.keynook.settings();
    settings.approval = true;
    host.keynook.settings_file().save(&settings).unwrap();
}

fn new_host(home: &Path, yes: bool) -> TestHost {
    let root = home.join("app");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(".env.example"),
        "OPENAI_API_KEY=\nGH_TOKEN=\nPORT=\n",
    )
    .unwrap();
    let host = TestHost {
        keynook: Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(MemoryStore::with(&[
                ("OPENAI_API_KEY", VALUE),
                ("STRIPE_KEY", "rk_test_1234567890"),
            ])),
            approver: Arc::new(FixedApprover(Approval::Approved)),
            store_name: "test store",
        },
        project: Some(Project::find(&root)),
        person_says_yes: yes,
        asked: Cell::new(0),
        copied: Cell::new(0),
    };
    approval_on(&host);
    host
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
    let host = host(home.path(), true);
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
    assert!(shown.contains("All keys"));
    assert!(shown.contains("STRIPE_KEY"));
    assert_eq!(screen.selected_key().map(KeyName::as_str), Some("GH_TOKEN"));
}

#[test]
fn tab_shows_every_value_only_after_the_person_confirms() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    assert!(!drawn(&mut screen).contains(VALUE));
    // From a missing key's row, too: tab is about the whole list.
    press(&mut screen, &host, KeyCode::Tab);
    assert_eq!(host.asked.get(), 1);
    let shown = drawn(&mut screen);
    assert!(shown.contains(VALUE), "{shown}");
    assert!(
        shown.contains("rk_test_1234567890"),
        "every value shows, not only the selected one"
    );
    assert!(shown.contains("values shown"), "the header says so");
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
    assert_eq!(host.asked.get(), 1, "asks once per view");
    press(&mut screen, &host, KeyCode::Esc);
    assert!(!drawn(&mut screen).contains(VALUE), "escape hides them");
}

#[test]
fn a_refusal_shows_nothing_and_copies_nothing() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), false);
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    press(&mut screen, &host, KeyCode::Tab);
    press(&mut screen, &host, KeyCode::Char('c'));
    let shown = drawn(&mut screen);
    assert!(!shown.contains(VALUE));
    assert_eq!(host.copied.get(), 0);
    assert!(shown.contains("Not approved."));
}

#[test]
fn enter_on_a_missing_key_asks_for_its_value_without_echoing_it() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    let host = host(home.path(), true);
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
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    for (key, title) in [
        ('a', "New key"),
        ('e', "Edit OPENAI_API_KEY"),
        ('r', "Rename OPENAI_API_KEY"),
        ('d', "Delete OPENAI_API_KEY"),
        ('s', "Settings"),
    ] {
        press(&mut screen, &host, KeyCode::Char(key));
        let lines = render(&mut screen, 100, 24);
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
        let list_line = lines
            .iter()
            .find(|l| text(l).contains("STRIPE_KEY"))
            .unwrap();
        assert!(
            list_line
                .iter()
                .any(|s| s.text.contains("STRIPE_KEY") && s.tone == Tone::Dim),
            "the list behind is dimmed"
        );
        press(&mut screen, &host, KeyCode::Esc);
        assert_eq!(screen.mode, Mode::Browse);
    }
}

#[test]
fn search_narrows_the_list() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('/'));
    type_text(&mut screen, &host, "stripe");
    let lines: Vec<String> = render(&mut screen, 100, 24).iter().map(text).collect();
    let header = lines.iter().position(|l| l.contains("keynook")).unwrap();
    let search = lines.iter().position(|l| l.contains("/ stripe")).unwrap();
    assert!(
        search > header && search <= header + 2,
        "the search sits under the header: {lines:?}"
    );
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
    press(&mut screen, &host, KeyCode::Esc);
    let cleared = drawn(&mut screen);
    assert!(
        cleared.contains("OPENAI_API_KEY") && !cleared.contains("/ stripe"),
        "esc clears it"
    );
}

#[test]
fn delete_asks_first() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "OPENAI_API_KEY");
    press(&mut screen, &host, KeyCode::Char('d'));
    assert!(matches!(screen.mode, Mode::ConfirmDelete(_)));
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
fn turning_approval_off_needs_the_person() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), false);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('s'));
    press(&mut screen, &host, KeyCode::Enter);
    assert!(host.keynook.settings().approval, "a refusal keeps it on");
    let yes = TestHost {
        person_says_yes: true,
        ..host
    };
    press(&mut screen, &yes, KeyCode::Enter);
    assert!(!yes.keynook.settings().approval);
    press(&mut screen, &yes, KeyCode::Enter);
    assert!(
        yes.keynook.settings().approval,
        "turning it on needs no prompt"
    );
    assert_eq!(
        yes.asked.get(),
        2,
        "one refusal, one yes, nothing for turning it on"
    );
}

#[test]
fn fits_a_narrow_terminal() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
            approver: Arc::new(FixedApprover(Approval::Approved)),
            store_name: "test store",
        },
        project: project.then(|| Project::find(&root)),
        person_says_yes: true,
        asked: Cell::new(0),
        copied: Cell::new(0),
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
        assert!(shown.contains("No keys yet. Press a to add one"), "{shown}");
        assert!(shown.contains("keynook scan"), "{shown}");
        assert_eq!(
            shown.contains("OPENAI_API_KEY"),
            in_project,
            "a project's missing key is listed above it: {shown}"
        );
        type_text(&mut screen, &host, "/zzz");
        let searched = drawn(&mut screen);
        assert!(!searched.contains("No keys yet"), "{searched}");
    }
}

#[test]
fn the_first_open_greets_in_the_centred_panel_once() {
    let home = tempfile::tempdir().unwrap();
    let host = new_host(home.path(), true);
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
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    assert!(
        drawn(&mut screen).contains("w share"),
        "the footer offers w"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share STRIPE_KEY everywhere"), "{shown}");
    assert!(shown.contains("coding agents included"), "{shown}");
    press(&mut screen, &host, KeyCode::Esc);
    assert!(
        host.keynook.shared_keys().load().is_empty(),
        "escape shares nothing"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert_eq!(host.asked.get(), 1, "sharing asks the person");
    let shown = drawn(&mut screen);
    assert!(shown.contains("◆ shared"), "{shown}");
    assert!(shown.contains("◆ 1 key shared everywhere"), "{shown}");
    press(&mut screen, &host, KeyCode::Char('w'));
    press(&mut screen, &host, KeyCode::Esc);
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("w unshare"),
        "the footer says what w does now: {shown}"
    );
    press(&mut screen, &host, KeyCode::Char('w'));
    assert!(drawn(&mut screen).contains("Stop sharing STRIPE_KEY"));
    press(&mut screen, &host, KeyCode::Char('y'));
    let shown = drawn(&mut screen);
    assert!(!shown.contains("◆ shared"), "{shown}");
    assert!(!shown.contains("shared everywhere"), "{shown}");
}

#[test]
fn deleting_or_renaming_a_shared_key_keeps_the_list_true() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    for width in [60, 80, 100] {
        let lines = render(&mut screen, width, 20);
        let footer = lines
            .iter()
            .map(text)
            .rfind(|l| l.contains("q quit"))
            .unwrap();
        assert!(
            footer
                .trim_end_matches(['│', ' '])
                .ends_with("? more  q quit"),
            "{width}: {footer}"
        );
        if width >= 80 {
            assert!(footer.contains("w share"), "{width}: {footer}");
        }
        assert!(footer.chars().count() <= width, "{width}: {footer}");
    }
}

#[test]
fn approvals_until_revoked_need_the_person() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('s'));
    press(&mut screen, &host, KeyCode::Down);
    // 15 minutes, then 1, 4 and 8 hours, then until revoked.
    for _ in 0..3 {
        press(&mut screen, &host, KeyCode::Right);
    }
    assert_eq!(host.asked.get(), 0, "a fixed length asks nothing");
    press(&mut screen, &host, KeyCode::Right);
    assert_eq!(host.asked.get(), 1);
    assert_eq!(
        host.keynook.settings().grant_minutes,
        keynook_core::settings::UNTIL_REVOKED
    );
    assert!(drawn(&mut screen).contains("until revoked"));
}

#[test]
fn a_new_key_can_be_shared_as_it_is_saved() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    for c in "NEW_KEY".chars() {
        press(&mut screen, &host, KeyCode::Char(c));
    }
    press(&mut screen, &host, KeyCode::Enter);
    for c in "value-123456".chars() {
        press(&mut screen, &host, KeyCode::Char(c));
    }
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share  no"), "{shown}");
    assert!(shown.contains("tab share"), "{shown}");
    press(&mut screen, &host, KeyCode::Tab);
    assert!(drawn(&mut screen).contains("Share  ◆ yes"));
    press(&mut screen, &host, KeyCode::Enter);
    let name = KeyName::new("NEW_KEY").unwrap();
    assert!(host.keynook.value(&name).unwrap().is_some());
    assert!(host.keynook.shared_keys().load().contains(&name));
    assert_eq!(host.asked.get(), 1, "sharing asks the person");
}

fn click(screen: &mut Screen, host: &dyn Host, x: usize, y: usize) {
    screen.mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x as u16,
            row: y as u16,
            modifiers: KeyModifiers::NONE,
        },
        host,
    );
}

/// Where `needle` first appears on the screen as drawn, as column and line.
fn find(screen: &mut Screen, needle: &str) -> (usize, usize) {
    let shown = drawn(screen);
    for (y, line) in shown.lines().enumerate() {
        if let Some(at) = line.find(needle) {
            return (line[..at].chars().count(), y);
        }
    }
    panic!("{needle} isn't on screen:\n{shown}");
}

#[test]
fn a_click_selects_a_key_and_a_second_click_acts_on_it() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    let (x, y) = find(&mut screen, "STRIPE_KEY");
    click(&mut screen, &host, x, y);
    assert_eq!(
        screen.selected_key().map(|k| k.as_str()),
        Some("STRIPE_KEY")
    );
    assert_eq!(host.asked.get(), 0, "selecting asks nothing");
    let (x, y) = find(&mut screen, "STRIPE_KEY");
    click(&mut screen, &host, x, y);
    assert!(
        drawn(&mut screen).contains("Copied"),
        "a click on the selected key copies it, as enter does"
    );
}

#[test]
fn the_wheel_moves_and_hints_are_buttons() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    drawn(&mut screen);
    let before = screen.selected_key().cloned();
    screen.mouse(
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        },
        &host,
    );
    assert_ne!(screen.selected_key().cloned(), before);
    let (x, y) = find(&mut screen, "a add");
    click(&mut screen, &host, x + 2, y);
    assert!(drawn(&mut screen).contains("New key"));
    let (x, y) = find(&mut screen, "esc cancel");
    click(&mut screen, &host, x, y);
    assert!(!drawn(&mut screen).contains("New key"));
}

#[test]
fn panels_answer_clicks_and_close_on_a_click_outside() {
    let home = tempfile::tempdir().unwrap();
    let host = new_host(home.path(), true);
    let mut screen = Screen::new(&host);
    let (x, y) = find(&mut screen, "Go to my keys");
    click(&mut screen, &host, x, y);
    assert!(!drawn(&mut screen).contains("Welcome to Keynook"));
    press(&mut screen, &host, KeyCode::Char('s'));
    let (x, y) = find(&mut screen, "Settings");
    click(&mut screen, &host, x, y);
    assert!(
        drawn(&mut screen).contains("Settings"),
        "a click inside keeps it open"
    );
    click(&mut screen, &host, 0, 0);
    assert!(
        !drawn(&mut screen).contains("One approval lasts"),
        "outside closes it"
    );
}

#[test]
fn a_click_outside_never_loses_what_is_typed() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    press(&mut screen, &host, KeyCode::Char('X'));
    drawn(&mut screen);
    click(&mut screen, &host, 0, 0);
    assert!(drawn(&mut screen).contains("New key"));
}

#[test]
fn a_wide_terminal_shows_the_view_in_a_centred_card() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    let lines: Vec<String> = render(&mut screen, 160, 30).iter().map(text).collect();
    let top = lines.iter().find(|l| l.contains('╭')).unwrap();
    let bottom = lines.iter().find(|l| l.contains('╰')).unwrap();
    let left = top.chars().position(|c| c == '╭').unwrap();
    assert_eq!(
        left, 24,
        "centred: (160 - 112) / 2 columns on the left: {top}"
    );
    assert_eq!(bottom.chars().position(|c| c == '╰'), Some(left));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("│  ") && l.contains("OPENAI_API_KEY"))
    );
    // A click still lands where the key is drawn inside the card.
    let (y, line) = lines
        .iter()
        .enumerate()
        .rfind(|(_, l)| l.contains("STRIPE_KEY"))
        .unwrap();
    let x = line[..line.find("STRIPE_KEY").unwrap()].chars().count();
    assert!(x > left);
    click(&mut screen, &host, x, y);
    assert_eq!(
        screen.selected_key().map(|k| k.as_str()),
        Some("STRIPE_KEY")
    );
}

fn hover(screen: &mut Screen, host: &dyn Host, x: usize, y: usize) {
    screen.mouse(
        MouseEvent {
            kind: MouseEventKind::Moved,
            column: x as u16,
            row: y as u16,
            modifiers: KeyModifiers::NONE,
        },
        host,
    );
}

#[test]
fn settings_always_shows_on_the_bottom_line() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    for width in [80, 100, 120, 200] {
        let shown: Vec<String> = render(&mut screen, width, 30).iter().map(text).collect();
        let footer = shown.iter().rfind(|l| l.contains("q quit")).unwrap();
        assert!(footer.contains("s settings"), "{width}: {footer}");
    }
}

#[test]
fn the_mouse_lights_what_it_is_over() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    let (x, y) = find(&mut screen, "a add");
    hover(&mut screen, &host, x + 1, y);
    assert_eq!(screen.lit().len(), 1, "the hint under the mouse is lit");
    let (x, y) = find(&mut screen, "STRIPE_KEY");
    hover(&mut screen, &host, x, y);
    assert!(screen.lit().is_empty());
    let line = drawn(&mut screen)
        .lines()
        .find(|l| l.contains("STRIPE_KEY"))
        .unwrap()
        .to_owned();
    assert!(
        line.contains('›'),
        "the row under the mouse shows a marker: {line}"
    );
}

#[test]
fn arrows_and_enter_press_a_panels_buttons_like_a_click() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    select(&mut screen, &host, "STRIPE_KEY");
    press(&mut screen, &host, KeyCode::Char('w'));
    drawn(&mut screen);
    press(&mut screen, &host, KeyCode::Right);
    assert_eq!(screen.focus, Some(0), "the first button lights");
    drawn(&mut screen);
    assert_eq!(screen.lit().len(), 1);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(
        host.keynook
            .shared_keys()
            .load()
            .contains(&KeyName::new("STRIPE_KEY").unwrap()),
        "enter pressed y share"
    );
    // In a typing panel, enter with nothing lit still saves; lit, it presses that button.
    press(&mut screen, &host, KeyCode::Char('a'));
    type_text(&mut screen, &host, "NEW_KEY");
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "value-123456");
    drawn(&mut screen);
    press(&mut screen, &host, KeyCode::Right);
    press(&mut screen, &host, KeyCode::Right);
    press(&mut screen, &host, KeyCode::Enter);
    assert!(
        drawn(&mut screen).contains("Share  ◆ yes"),
        "enter pressed tab share"
    );
    press(&mut screen, &host, KeyCode::Enter);
    assert!(
        host.keynook
            .value(&KeyName::new("NEW_KEY").unwrap())
            .unwrap()
            .is_some()
    );
}

#[test]
fn hints_answer_clicks_inside_the_card() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    let lines: Vec<String> = render(&mut screen, 150, 39).iter().map(text).collect();
    let y = lines.iter().position(|l| l.contains("s settings")).unwrap();
    let x = lines[y][..lines[y].find("s settings").unwrap()]
        .chars()
        .count();
    let footer_hits: Vec<_> = screen.hits.iter().filter(|h| h.y == y).collect();
    assert!(
        !footer_hits.is_empty(),
        "hits on the footer line {y}: {:?}",
        screen.hits
    );
    click(&mut screen, &host, x + 1, y);
    assert!(
        matches!(screen.mode, Mode::Settings { .. }),
        "{:?}",
        screen.hits
    );
}
