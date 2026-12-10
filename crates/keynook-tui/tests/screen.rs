//! Drives the full-screen view through keys and reads what it would draw.

use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use keynook_core::approval::{Approval, FixedApprover};
use keynook_core::paths::KeynookEnvironment;
use keynook_core::project::{EnvName, Project};
use keynook_core::store::MemoryStore;
use keynook_core::{KeyName, Keynook, KeynookError, SecretValue};
use keynook_tui::{Host, Mode, Page, Row, SHAKE_FRAMES, Screen, Tone, render, text};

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
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    type_new_key(&mut screen, &host, "NEW_KEY");
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share  ● shared  ○ private"), "{shown}");
    assert!(
        shown.contains("every new terminal and app gets it"),
        "{shown}"
    );
    assert!(shown.contains("tab switch"), "{shown}");
    press(&mut screen, &host, KeyCode::Enter);
    let name = KeyName::new("NEW_KEY").unwrap();
    assert!(host.keynook.value(&name).unwrap().is_some());
    assert!(host.keynook.shared_keys().load().contains(&name));
    assert_eq!(host.asked.get(), 1, "sharing asks the person");
}

#[test]
fn tab_keeps_a_new_key_private() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    type_new_key(&mut screen, &host, "NEW_KEY");
    press(&mut screen, &host, KeyCode::Tab);
    let shown = drawn(&mut screen);
    assert!(shown.contains("○ shared  ● private"), "{shown}");
    press(&mut screen, &host, KeyCode::Enter);
    let name = KeyName::new("NEW_KEY").unwrap();
    assert!(host.keynook.value(&name).unwrap().is_some());
    assert!(!host.keynook.shared_keys().load().contains(&name));
    assert_eq!(host.asked.get(), 0, "a private key asks nothing");
}

#[test]
fn new_key_on_your_keys_offers_no_profiles() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
    press(&mut screen, &host, KeyCode::Char('a'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("Share  ● shared  ○ private"), "{shown}");
    for profile in ["○ dev", "○ qa", "○ prod"] {
        assert!(
            !shown.contains(profile),
            "profiles are on their page: {shown}"
        );
    }
    // Tab and shift-tab only switch between shared and private.
    press(&mut screen, &host, KeyCode::Tab);
    press(&mut screen, &host, KeyCode::Tab);
    assert!(drawn(&mut screen).contains("● shared  ○ private"));
    press(&mut screen, &host, KeyCode::BackTab);
    assert!(drawn(&mut screen).contains("○ shared  ● private"));
}

#[test]
fn profile_values_stay_on_the_profiles_page() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    let header = &lines[0];
    assert!(
        header
            .iter()
            .any(|s| s.tone == Tone::Chip && s.text == " dev "),
        "the header names the profile as a chip: {}",
        text(header)
    );
    let shown = drawn(&mut screen);
    assert!(
        !shown.contains("GH_TOKEN"),
        "profile keys stay on the Profiles page: {shown}"
    );
    assert!(
        shown.contains("1 more comes from dev · p shows it"),
        "{shown}"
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
    let host = host(home.path(), true);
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
    assert!(shown.contains("keynook  Profiles"), "{shown}");
    let at = |text: &str| {
        shown
            .find(text)
            .unwrap_or_else(|| panic!("{text} isn't shown: {shown}"))
    };
    let order = [
        "app", "● dev", "GH_TOKEN", "○ prod", "blog", "○ qa", "BLOG_KEY",
    ];
    assert!(
        order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "the project here first, then the others: {shown}"
    );
    assert!(!shown.contains("quiet"), "{shown}");
    assert!(shown.contains("asks every time"), "prod warns: {shown}");
    assert!(shown.contains("in use"), "{shown}");
    for hidden in ["token-1", "blog-secret"] {
        assert!(!shown.contains(hidden), "values stay hidden: {shown}");
    }
    assert!(
        screen
            .selected_row()
            .is_some_and(|row| is_profile(row, "app", "dev")),
        "opens on the profile in use"
    );

    // Enter on prod uses it.
    select_row(&mut screen, &host, |row| is_profile(row, "app", "prod"));
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(
        host.keynook.plan(&project).unwrap().environment,
        Some(profile("prod"))
    );

    // a adds a value to the selected profile; tab and shift-tab pick another of the
    // project's profiles, and never share it or keep it as your own key.
    press(&mut screen, &host, KeyCode::Char('a'));
    let shown = drawn(&mut screen);
    assert!(shown.contains("New key in app"), "{shown}");
    assert!(shown.contains("○ dev  ● prod"), "{shown}");
    assert!(!shown.contains("prod asks you every time"), "{shown}");
    type_text(&mut screen, &host, "new_key");
    press(&mut screen, &host, KeyCode::Tab);
    assert!(drawn(&mut screen).contains("● dev  ○ prod"));
    press(&mut screen, &host, KeyCode::Enter);
    type_text(&mut screen, &host, "new-value-1");
    press(&mut screen, &host, KeyCode::BackTab);
    assert!(drawn(&mut screen).contains("○ dev  ● prod"));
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
    assert!(drawn(&mut screen).contains("Rename NEW_KEY in prod"));
    for _ in 0.."NEW_KEY".len() {
        press(&mut screen, &host, KeyCode::Backspace);
    }
    type_text(&mut screen, &host, "renamed");
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(stored("NEW_KEY"), None);
    assert_eq!(stored("RENAMED").as_deref(), Some("changed-2"));
    press(&mut screen, &host, KeyCode::Char('d'));
    assert!(drawn(&mut screen).contains("Delete RENAMED from prod"));
    press(&mut screen, &host, KeyCode::Char('y'));
    assert_eq!(stored("RENAMED"), None);

    // Another project's value copies after the person approves.
    select_row(
        &mut screen,
        &host,
        |row| matches!(row, Row::ProfileKey { name, .. } if name.as_str() == "BLOG_KEY"),
    );
    press(&mut screen, &host, KeyCode::Enter);
    assert_eq!(host.copied.get(), 1);

    // n makes a profile in the selected row's project.
    press(&mut screen, &host, KeyCode::Char('n'));
    assert!(drawn(&mut screen).contains("New profile for blog"));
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
    assert!(drawn(&mut screen).contains("no keys · a to add one"));

    // r on a profile renames it; the project's values go with it.
    select_row(&mut screen, &host, |row| is_profile(row, "blog", "qa"));
    press(&mut screen, &host, KeyCode::Char('r'));
    assert!(drawn(&mut screen).contains("Rename the qa profile"));
    press(&mut screen, &host, KeyCode::Backspace);
    press(&mut screen, &host, KeyCode::Backspace);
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
    assert!(shown.contains("values shown"), "{shown}");
    assert!(
        shown.contains("prod-token-1") && shown.contains("blog-secret-9"),
        "{shown}"
    );
    press(&mut screen, &host, KeyCode::Tab);
    assert!(!drawn(&mut screen).contains("prod-token-1"));

    // d on a profile asks, then deletes it and its values; your own keys stay.
    select_row(&mut screen, &host, |row| is_profile(row, "app", "dev"));
    press(&mut screen, &host, KeyCode::Char('d'));
    assert!(drawn(&mut screen).contains("Delete the dev profile of app"));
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
    assert!(!drawn(&mut screen).contains("○ dev"));

    // p, or esc, goes back to the keys.
    press(&mut screen, &host, KeyCode::Char('p'));
    assert_eq!(screen.page, Page::Keys);
    assert!(drawn(&mut screen).contains("All keys"));
    press(&mut screen, &host, KeyCode::Char('p'));
    press(&mut screen, &host, KeyCode::Esc);
    assert_eq!(screen.page, Page::Keys);
    assert!(!screen.quit);
}

#[test]
fn settings_offer_project_shells_updates_and_uninstall() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    for _ in 0..4 {
        press(&mut screen, &host, KeyCode::Down);
    }
    press(&mut screen, &host, KeyCode::Enter);
    let project = host.project.clone().unwrap();
    assert!(host.keynook.projects().load(&project).unwrap().shell);
    assert_eq!(
        host.asked.get(),
        1,
        "loading keys in shells asks the person"
    );
    press(&mut screen, &host, KeyCode::Down);
    assert!(drawn(&mut screen).contains("Ask before .env files are read"));
    assert!(!host.keynook.settings().file_approval, "off by default");
    press(&mut screen, &host, KeyCode::Enter);
    assert!(host.keynook.settings().file_approval);
    assert_eq!(host.asked.get(), 1, "turning it on doesn't ask");
    press(&mut screen, &host, KeyCode::Enter);
    assert!(!host.keynook.settings().file_approval);
    assert_eq!(host.asked.get(), 2, "turning it off asks the person");
    for _ in 0..3 {
        press(&mut screen, &host, KeyCode::Down);
    }
    press(&mut screen, &host, KeyCode::Enter);
    assert!(matches!(screen.mode, Mode::ConfirmUninstall));
    press(&mut screen, &host, KeyCode::Esc);
    assert!(!screen.quit, "esc keeps Keynook");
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
        left, 18,
        "centred: (160 - 124) / 2 columns on the left: {top}"
    );
    assert_eq!(bottom.chars().position(|c| c == '╰'), Some(left));
    assert!(
        lines
            .iter()
            .any(|l| l.contains("│  ") && l.contains("OPENAI_API_KEY"))
    );
    // The selected row carries the rail, inside the card.
    let selected = lines
        .iter()
        .find(|l| l.contains('▌'))
        .expect("a rail on the selected row");
    assert!(selected.chars().position(|c| c == '▌').unwrap() > left);
}

#[test]
fn panels_share_the_lists_rail_and_deleting_ones_are_red() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    assert!(tones(&mut screen, "Delete STRIPE_KEY").contains(&Tone::Error));
    press(&mut screen, &host, KeyCode::Esc);
    press(&mut screen, &host, KeyCode::Char('e'));
    let title = tones(&mut screen, "Edit STRIPE_KEY");
    assert!(title.contains(&Tone::Accent) && !title.contains(&Tone::Error));
    press(&mut screen, &host, KeyCode::Esc);
    // Settings: the chosen row has the rail, and on and off carry symbols.
    press(&mut screen, &host, KeyCode::Char('s'));
    let shown = drawn(&mut screen);
    assert!(
        shown.contains("▌ Ask before a project reads its keys"),
        "{shown}"
    );
    assert!(shown.contains("● on"), "{shown}");
    assert!(tones(&mut screen, "Ask before a project").contains(&Tone::Selected));
}

#[test]
fn the_selected_row_has_a_rail_an_accent_name_and_bright_details() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    let host = host(home.path(), true);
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
    let host = host(home.path(), true);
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
fn tab_keeps_the_new_key_panel_still_and_its_keys_centred() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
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
    assert!(
        drawn(&mut screen).contains("● shared"),
        "new keys are shared"
    );
    press(&mut screen, &host, KeyCode::Tab);
    assert!(drawn(&mut screen).contains("● private"));
    let (after, _) = frame(&mut screen);
    assert_eq!(before, after, "tab doesn't move or resize the panel");
    // Inside the panel's edges, as much room left of the keys as right of them.
    let chars: Vec<char> = keys.chars().collect();
    let left_edge = chars.iter().position(|&c| c == '│').unwrap();
    let right_edge = chars.iter().rposition(|&c| c == '│').unwrap();
    let inside: String = chars[left_edge + 1..right_edge].iter().collect();
    let lead = inside.len() - inside.trim_start().len();
    let trail = inside.len() - inside.trim_end().len();
    assert!(lead.abs_diff(trail) <= 1, "centred: {inside:?}");
}

#[test]
fn the_bottom_line_groups_the_selected_keys_actions_apart_from_the_rest() {
    let home = tempfile::tempdir().unwrap();
    let host = host(home.path(), true);
    let mut screen = Screen::new(&host);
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
        // In a project, p profiles takes the room; / search stays under ? more.
        "p profiles",
        "s settings",
        "? more",
        "q quit",
    ] {
        assert!(footer.contains(hint), "{hint} in {footer}");
    }
    // The key's actions first, then a gap, then the rest ending at the card's right edge.
    let gap = footer.find("w share").unwrap() + "w share".len();
    assert!(footer[gap..].starts_with("     "), "{footer}");
    assert!(footer.trim_end().ends_with("q quit   │"), "{footer:?}");
}

#[test]
fn a_value_that_cant_be_read_shows_so_and_the_others_still_show() {
    let home = tempfile::tempdir().unwrap();
    let mut host = host(home.path(), true);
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
    let mut host = host(home.path(), true);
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
            row.contains("◆ shared"),
            "what follows the value stays: {row}"
        );
    }
}
