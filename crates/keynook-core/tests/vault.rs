use std::sync::{Arc, Mutex};

use keynook_core::apps_profile::OverrideLog;
use keynook_core::dotenv;
use keynook_core::memory::{MemorySession, MemoryStore};
use keynook_core::project::Profile;
use keynook_core::registry::{Entry, Registry};
use keynook_core::vault::*;
use keynook_core::{KeyName, KeyScope, KeynookError, SecretValue, Stored};

fn name(raw: &str) -> KeyName {
    KeyName::new(raw).unwrap()
}

fn secret(raw: &str) -> SecretValue {
    SecretValue::new(raw).unwrap()
}

struct Fixture {
    _directory: tempfile::TempDir,
    directory: std::path::PathBuf,
    store: Arc<MemoryStore>,
    session: Arc<MemorySession>,
    vault: Vault,
}

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_owned();
    let store = Arc::new(MemoryStore::default());
    let session = Arc::new(MemorySession::default());
    let vault = Vault::new(
        Registry::new(path.join("keys")),
        store.clone(),
        Some(session.clone()),
    );
    Fixture {
        _directory: directory,
        directory: path,
        store,
        session,
        vault,
    }
}

impl Fixture {
    fn published(&self, raw: &str) -> Option<String> {
        self.session.values.lock().unwrap().get(raw).cloned()
    }

    fn stored(&self, raw: &str) -> Option<SecretValue> {
        self.store.items.lock().unwrap().get(raw).cloned()
    }
}

#[test]
fn add_stores_registers_and_publishes() {
    let f = fixture();
    assert_eq!(
        f.vault
            .add(&name("GH_TOKEN"), &secret("ghp_one"), KeyScope::Everywhere)
            .unwrap(),
        Publication::Published
    );
    assert_eq!(f.vault.names().unwrap(), vec![name("GH_TOKEN")]);
    assert_eq!(f.stored("GH_TOKEN"), Some(secret("ghp_one")));
    assert_eq!(f.published("GH_TOKEN").as_deref(), Some("ghp_one"));
}

#[test]
fn add_refuses_a_key_that_exists() {
    let f = fixture();
    f.vault
        .add(&name("GH_TOKEN"), &secret("ghp_one"), KeyScope::Everywhere)
        .unwrap();
    assert!(
        f.vault
            .add(&name("GH_TOKEN"), &secret("other"), KeyScope::Everywhere)
            .is_err()
    );
    assert_eq!(f.stored("GH_TOKEN"), Some(secret("ghp_one")));
}

#[test]
fn update_needs_a_registered_key() {
    let f = fixture();
    assert!(f.vault.update(&name("GH_TOKEN"), &secret("x")).is_err());
    assert!(f.store.items.lock().unwrap().is_empty());
}

#[test]
fn remove_deletes_everywhere() {
    let f = fixture();
    f.vault
        .add(&name("GH_TOKEN"), &secret("ghp_one"), KeyScope::Everywhere)
        .unwrap();
    assert_eq!(
        f.vault.remove(&name("GH_TOKEN")).unwrap(),
        Removal {
            had_value: true,
            session: Publication::Published
        }
    );
    assert!(f.vault.names().unwrap().is_empty());
    assert_eq!(f.stored("GH_TOKEN"), None);
    assert_eq!(f.published("GH_TOKEN"), None);
}

#[test]
fn rename_keeps_the_value_and_the_place_in_the_list() {
    let f = fixture();
    for (key, value) in [("A_KEY", "a"), ("OLD_KEY", "old-value"), ("Z_KEY", "z")] {
        f.vault
            .add(&name(key), &secret(value), KeyScope::Everywhere)
            .unwrap();
    }
    assert_eq!(
        f.vault.rename(&name("OLD_KEY"), &name("NEW_KEY")).unwrap(),
        Publication::Published
    );
    assert_eq!(
        f.vault.names().unwrap(),
        vec![name("A_KEY"), name("NEW_KEY"), name("Z_KEY")]
    );
    assert_eq!(f.stored("NEW_KEY"), Some(secret("old-value")));
    assert_eq!(f.stored("OLD_KEY"), None);
    assert_eq!(f.published("OLD_KEY"), None);
    assert_eq!(f.published("NEW_KEY").as_deref(), Some("old-value"));
}

#[test]
fn rename_refuses_a_taken_name() {
    let f = fixture();
    f.vault
        .add(&name("A_KEY"), &secret("a"), KeyScope::Everywhere)
        .unwrap();
    f.vault
        .add(&name("B_KEY"), &secret("b"), KeyScope::Everywhere)
        .unwrap();
    assert!(f.vault.rename(&name("A_KEY"), &name("B_KEY")).is_err());
    assert_eq!(f.stored("B_KEY"), Some(secret("b")));
}

#[test]
fn status_compares_the_session_with_the_store() {
    let f = fixture();
    for key in ["CURRENT", "STALE", "ABSENT", "MISSING", "LOCKED"] {
        f.vault
            .add(
                &name(key),
                &secret(&format!("value-{key}")),
                KeyScope::Everywhere,
            )
            .unwrap();
    }
    {
        let mut values = f.session.values.lock().unwrap();
        values.insert("STALE".into(), "old".into());
        values.remove("ABSENT");
    }
    f.store.items.lock().unwrap().remove("MISSING");
    f.store.unreadable.lock().unwrap().insert("LOCKED".into());
    let statuses = f.vault.status().unwrap();
    assert_eq!(
        statuses.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["CURRENT", "STALE", "ABSENT", "MISSING", "LOCKED"]
    );
    assert_eq!(
        statuses
            .iter()
            .map(|s| s.session.clone())
            .collect::<Vec<_>>(),
        [
            SessionState::Current,
            SessionState::Stale,
            SessionState::Absent,
            SessionState::Stale,
            SessionState::Stale
        ]
    );
    assert_eq!(statuses[3].stored, Stored::Missing);
    assert_eq!(
        statuses[4].stored,
        Stored::Failed(KeynookError::new("locked"))
    );
}

#[test]
fn publish_all_reports_keys_with_no_value() {
    let f = fixture();
    f.vault
        .add(&name("A_KEY"), &secret("a"), KeyScope::Everywhere)
        .unwrap();
    f.vault
        .add(&name("B_KEY"), &secret("b"), KeyScope::Everywhere)
        .unwrap();
    f.store.items.lock().unwrap().remove("B_KEY");
    f.session.values.lock().unwrap().clear();
    let outcomes: Vec<Outcome> = f
        .vault
        .publish_all()
        .unwrap()
        .into_iter()
        .map(|r| r.outcome)
        .collect();
    assert_eq!(outcomes, [Outcome::Published, Outcome::Missing]);
    assert_eq!(f.published("A_KEY").as_deref(), Some("a"));
}

#[test]
fn shells_scope_keeps_a_key_out_of_the_session() {
    let f = fixture();
    assert_eq!(
        f.vault
            .add(&name("SHELL_ONLY"), &secret("s"), KeyScope::Shells)
            .unwrap(),
        Publication::KeptOutOfApps
    );
    assert_eq!(f.published("SHELL_ONLY"), None);
    assert_eq!(f.vault.shell_names().unwrap(), vec![name("SHELL_ONLY")]);
    assert_eq!(
        f.vault.update(&name("SHELL_ONLY"), &secret("t")).unwrap(),
        Publication::KeptOutOfApps
    );
    assert_eq!(f.published("SHELL_ONLY"), None);
}

#[test]
fn on_demand_keys_reach_no_shell() {
    let f = fixture();
    f.vault
        .add(&name("EVERY_KEY"), &secret("e"), KeyScope::Everywhere)
        .unwrap();
    f.vault
        .add(&name("ASKED_KEY"), &secret("a"), KeyScope::OnDemand)
        .unwrap();
    assert_eq!(f.vault.shell_names().unwrap(), vec![name("EVERY_KEY")]);
    assert_eq!(
        f.vault.names().unwrap(),
        vec![name("EVERY_KEY"), name("ASKED_KEY")]
    );
}

#[test]
fn changing_the_scope_moves_the_key_in_and_out_of_the_session() {
    let f = fixture();
    f.vault
        .add(&name("GH_TOKEN"), &secret("ghp_one"), KeyScope::Everywhere)
        .unwrap();
    assert_eq!(
        f.vault
            .set_scope(KeyScope::OnDemand, &name("GH_TOKEN"))
            .unwrap(),
        Publication::KeptOutOfApps
    );
    assert_eq!(f.published("GH_TOKEN"), None);
    assert_eq!(
        f.vault.scope(&name("GH_TOKEN")).unwrap(),
        KeyScope::OnDemand
    );
    assert_eq!(
        f.vault
            .set_scope(KeyScope::Everywhere, &name("GH_TOKEN"))
            .unwrap(),
        Publication::Published
    );
    assert_eq!(f.published("GH_TOKEN").as_deref(), Some("ghp_one"));
}

#[test]
fn rename_keeps_the_scope() {
    let f = fixture();
    f.vault
        .add(&name("OLD_KEY"), &secret("v"), KeyScope::Shells)
        .unwrap();
    assert_eq!(
        f.vault.rename(&name("OLD_KEY"), &name("NEW_KEY")).unwrap(),
        Publication::KeptOutOfApps
    );
    assert_eq!(f.vault.scope(&name("NEW_KEY")).unwrap(), KeyScope::Shells);
    assert_eq!(f.published("NEW_KEY"), None);
}

#[test]
fn publish_all_withdraws_keys_kept_out_of_apps() {
    let f = fixture();
    f.vault
        .add(&name("APP_KEY"), &secret("a"), KeyScope::Everywhere)
        .unwrap();
    f.vault
        .add(&name("SHELL_KEY"), &secret("s"), KeyScope::Shells)
        .unwrap();
    f.session
        .values
        .lock()
        .unwrap()
        .insert("SHELL_KEY".into(), "s".into());
    let needs = |f: &Fixture| {
        f.vault
            .status()
            .unwrap()
            .iter()
            .map(KeyStatus::needs_publish)
            .collect::<Vec<_>>()
    };
    assert_eq!(needs(&f), [false, true]);
    let outcomes: Vec<Outcome> = f
        .vault
        .publish_all()
        .unwrap()
        .into_iter()
        .map(|r| r.outcome)
        .collect();
    assert_eq!(outcomes, [Outcome::Published, Outcome::KeptOutOfApps]);
    assert_eq!(f.published("SHELL_KEY"), None);
    assert_eq!(needs(&f), [false, false]);
}

#[test]
fn without_a_session_apps_get_nothing_and_nothing_needs_publishing() {
    let directory = tempfile::tempdir().unwrap();
    let vault = Vault::new(
        Registry::new(directory.path().join("keys")),
        Arc::new(MemoryStore::default()),
        None,
    );
    assert_eq!(
        vault
            .add(&name("A_KEY"), &secret("a"), KeyScope::Everywhere)
            .unwrap(),
        Publication::NoApps
    );
    let status = vault.status().unwrap();
    assert_eq!(status[0].session, SessionState::Unavailable);
    assert!(!status[0].needs_publish());
    assert_eq!(vault.publish_all().unwrap()[0].outcome, Outcome::NoApps);
    assert_eq!(vault.shell_names().unwrap(), vec![name("A_KEY")]);
}

#[test]
fn import_adds_new_keys_and_keeps_existing_ones() {
    let f = fixture();
    f.vault
        .add(&name("ALREADY"), &secret("keynook"), KeyScope::Everywhere)
        .unwrap();
    let lines = dotenv::parse(
        "NEW_ONE=one\nALREADY=from-file\nexport NEW_TWO='two'\nNEW_ONE=one-again\nlower_case=x\nHOME_DIR=$HOME\n",
    );
    let preview = f
        .vault
        .import_lines(&lines, None, KeyScope::Everywhere, true)
        .unwrap();
    assert_eq!(preview.imported, vec![name("NEW_ONE"), name("NEW_TWO")]);
    assert_eq!(f.vault.names().unwrap(), vec![name("ALREADY")]);
    let report = f
        .vault
        .import_lines(&lines, None, KeyScope::Shells, false)
        .unwrap();
    assert_eq!(report.imported, vec![name("NEW_ONE"), name("NEW_TWO")]);
    assert_eq!(report.already_in_keynook, vec![name("ALREADY")]);
    assert_eq!(
        report.skipped.iter().map(|s| s.line).collect::<Vec<_>>(),
        [5, 6]
    );
    assert_eq!(
        f.vault.value(&name("NEW_ONE")).unwrap(),
        secret("one-again")
    );
    assert_eq!(f.vault.value(&name("ALREADY")).unwrap(), secret("keynook"));
    assert_eq!(f.vault.scope(&name("NEW_TWO")).unwrap(), KeyScope::Shells);
    assert_eq!(f.published("NEW_ONE"), None);
}

#[test]
fn import_with_only_ignores_everything_else() {
    let f = fixture();
    let lines = dotenv::parse(
        "alias ll='ls -l'\nexport PATH=\"$HOME/bin:$PATH\"\nexport OPENAI_API_KEY=\"sk-test\"\nexport OTHER_TOKEN=other\n",
    );
    let only = [name("OPENAI_API_KEY"), name("MISSING_KEY")];
    let report = f
        .vault
        .import_lines(&lines, Some(&only), KeyScope::Everywhere, false)
        .unwrap();
    assert_eq!(report.imported, vec![name("OPENAI_API_KEY")]);
    assert!(report.skipped.is_empty());
    assert_eq!(report.not_found, vec![name("MISSING_KEY")]);
    assert_eq!(f.vault.names().unwrap(), vec![name("OPENAI_API_KEY")]);
}

#[test]
fn a_global_profile_gives_apps_its_values_under_the_plain_names() {
    let f = fixture();
    let chosen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let source = chosen.clone();
    let vault = f
        .vault
        .clone()
        .with_profile(move || {
            source
                .lock()
                .unwrap()
                .as_deref()
                .and_then(|p| Profile::new(p).ok())
        })
        .with_override_log(OverrideLog::new(&f.directory));
    vault
        .add(&name("STRIPE_KEY"), &secret("plain"), KeyScope::Everywhere)
        .unwrap();
    let prod = Profile::prod();
    let (stored, _) = vault
        .add_to_profile(
            &name("STRIPE_KEY"),
            &prod,
            &secret("live"),
            KeyScope::OnDemand,
        )
        .unwrap();
    assert_eq!(stored, name("STRIPE_KEY_PROD"));
    vault
        .add_to_profile(
            &name("DB_URL"),
            &prod,
            &secret("prod-db"),
            KeyScope::OnDemand,
        )
        .unwrap();
    vault
        .add(&name("LOCAL_TOKEN"), &secret("shell"), KeyScope::Shells)
        .unwrap();
    vault
        .add_to_profile(
            &name("LOCAL_TOKEN"),
            &prod,
            &secret("nope"),
            KeyScope::OnDemand,
        )
        .unwrap();
    // Ending in _PROD doesn't put a key in prod; only the person does.
    vault
        .add(
            &name("API_KEY_21ST_PROD"),
            &secret("own"),
            KeyScope::OnDemand,
        )
        .unwrap();
    assert_eq!(f.published("STRIPE_KEY").as_deref(), Some("plain"));

    *chosen.lock().unwrap() = Some("prod".into());
    vault.publish_all().unwrap();
    assert_eq!(f.published("STRIPE_KEY").as_deref(), Some("live"));
    assert_eq!(f.published("DB_URL").as_deref(), Some("prod-db"));
    assert_eq!(f.published("STRIPE_KEY_PROD"), None);
    assert_eq!(f.published("LOCAL_TOKEN"), None);
    assert_eq!(f.published("API_KEY_21ST"), None);
    let stripe = vault
        .status()
        .unwrap()
        .into_iter()
        .find(|s| s.name == name("STRIPE_KEY"))
        .unwrap();
    assert!(stripe.session == SessionState::Current && !stripe.needs_publish());

    vault
        .update(&name("STRIPE_KEY_PROD"), &secret("live-2"))
        .unwrap();
    assert_eq!(f.published("STRIPE_KEY").as_deref(), Some("live-2"));

    *chosen.lock().unwrap() = None;
    vault.publish_all().unwrap();
    assert_eq!(f.published("STRIPE_KEY").as_deref(), Some("plain"));
    assert_eq!(f.published("DB_URL"), None);
}

#[test]
fn keys_from_before_profiles_were_kept_stay_in_them_once() {
    let f = fixture();
    // A registry an older Keynook wrote, with no profiles file yet.
    f.vault
        .registry
        .update(|entries| {
            entries.push(Entry::new(name("DB_URL_PROD"), KeyScope::OnDemand));
            Ok(())
        })
        .unwrap();
    let book = f.vault.profile_book().unwrap();
    assert_eq!(
        book.key_for(&name("DB_URL"), &Profile::prod()),
        Some(&name("DB_URL_PROD"))
    );
    // The first new key saves that, and joins nothing by its name.
    f.vault
        .add(&name("API_KEY_21ST_DEV"), &secret("x"), KeyScope::Shells)
        .unwrap();
    let book = f.vault.profile_book().unwrap();
    assert!(book.member(&name("DB_URL_PROD")).is_some());
    assert!(book.member(&name("API_KEY_21ST_DEV")).is_none());
    // Renaming a key keeps it in its profile; removing it takes it out.
    f.vault
        .registry
        .update(|entries| {
            entries.retain(|e| e.name != name("DB_URL_PROD"));
            Ok(())
        })
        .unwrap();
    f.vault
        .add(&name("DB_URL_PROD"), &secret("db"), KeyScope::OnDemand)
        .unwrap();
    f.vault
        .rename(&name("DB_URL_PROD"), &name("DATABASE_URL_PROD"))
        .unwrap();
    let book = f.vault.profile_book().unwrap();
    assert_eq!(
        book.key_for(&name("DB_URL"), &Profile::prod()),
        Some(&name("DATABASE_URL_PROD"))
    );
    f.vault.remove(&name("DATABASE_URL_PROD")).unwrap();
    assert!(f.vault.profile_book().unwrap().members.is_empty());
}

#[test]
fn renaming_a_profile_renames_its_keys_and_deleting_keeps_them() {
    let f = fixture();
    let dev = Profile::dev();
    f.vault
        .add_to_profile(&name("DB_URL"), &dev, &secret("db"), KeyScope::Shells)
        .unwrap();
    f.vault
        .add(&name("ODD_NAME"), &secret("odd"), KeyScope::Shells)
        .unwrap();
    f.vault
        .put_in_profile(&name("ODD_NAME"), &name("TOKEN"), &dev)
        .unwrap();
    let local = Profile::new("local").unwrap();
    let renamed = f.vault.rename_profile(&dev, &local).unwrap();
    assert_eq!(renamed, [(name("DB_URL_DEV"), name("DB_URL_LOCAL"))]);
    let book = f.vault.profile_book().unwrap();
    assert_eq!(
        book.key_for(&name("DB_URL"), &local),
        Some(&name("DB_URL_LOCAL"))
    );
    assert_eq!(
        book.key_for(&name("TOKEN"), &local),
        Some(&name("ODD_NAME"))
    );
    assert_eq!(f.vault.value(&name("DB_URL_LOCAL")).unwrap(), secret("db"));
    let released = f.vault.delete_profile(&local).unwrap();
    assert_eq!(released.len(), 2);
    assert!(f.vault.is_registered(&name("DB_URL_LOCAL")).unwrap());
    assert!(f.vault.profile_book().unwrap().members.is_empty());
    assert!(
        f.vault
            .put_in_profile(&name("MISSING"), &name("X"), &Profile::prod())
            .is_err()
    );
}
