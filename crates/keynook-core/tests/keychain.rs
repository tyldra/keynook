//! Talks to the real login Keychain under a throwaway service prefix. Run it with
//! KEYNOOK_KEYCHAIN_TESTS=1 cargo test -p keynook-core --test keychain.
#![cfg(target_os = "macos")]

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use keynook_core::platform::account_name;
use keynook_core::platform::command::SystemCommandRunner;
use keynook_core::platform::macos::KeychainStore;
use keynook_core::vault::SecretStore;
use keynook_core::{KeyName, SecretValue};

#[test]
fn stores_reads_lists_and_removes_an_item() {
    if std::env::var("KEYNOOK_KEYCHAIN_TESTS").as_deref() != Ok("1") {
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let store = KeychainStore::new(
        &format!("keynook-test-{nanos}"),
        &account_name(),
        Arc::new(SystemCommandRunner),
    );
    let key = KeyName::new("ROUND_TRIP").unwrap();
    let value =
        SecretValue::new(r#"it's "quoted" $HOME \back\slash ключ ✓ # not a comment"#).unwrap();
    struct Cleanup<'a>(&'a KeychainStore, &'a KeyName);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = self.0.remove_value(self.1);
        }
    }
    let _cleanup = Cleanup(&store, &key);

    assert!(store.value(&key).unwrap().is_none());
    store.set_value(&value, &key).unwrap();
    assert_eq!(
        store.value(&key).unwrap().unwrap().exposed(),
        value.exposed()
    );
    store
        .set_value(&SecretValue::new("second").unwrap(), &key)
        .unwrap();
    assert_eq!(store.value(&key).unwrap().unwrap().exposed(), "second");
    assert_eq!(store.stored_names().unwrap(), vec!["ROUND_TRIP".to_owned()]);
    assert!(store.remove_value(&key).unwrap());
    assert!(!store.remove_value(&key).unwrap());
}
