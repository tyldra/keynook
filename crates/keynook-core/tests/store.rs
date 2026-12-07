//! Talks to this system's real secret store (the login Keychain, the Secret Service or
//! Credential Manager) under a throwaway service prefix. Run it with
//! KEYNOOK_STORE_TESTS=1 cargo test -p keynook-core --test store.

use std::time::{SystemTime, UNIX_EPOCH};

use keynook_core::paths::KeynookEnvironment;
use keynook_core::store::SecretStore;
use keynook_core::{KeyName, SecretValue, platform};

#[test]
fn stores_reads_lists_and_removes_an_item() {
    if std::env::var("KEYNOOK_STORE_TESTS").as_deref() != Ok("1") {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let prefix = format!("keynook-test-{nanos}");
    let environment = KeynookEnvironment::new(
        |name| (name == "KEYNOOK_SERVICE_PREFIX").then(|| prefix.clone()),
        folder.path().to_path_buf(),
    );
    let store = platform::current(&environment).store;
    let key = KeyName::new("ROUND_TRIP").unwrap();
    let value =
        SecretValue::new(r#"it's "quoted" $HOME \back\slash ключ ✓ # not a comment"#).unwrap();
    struct Cleanup<'a>(&'a dyn SecretStore, &'a KeyName);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = self.0.remove_value(self.1);
        }
    }
    let _cleanup = Cleanup(store.as_ref(), &key);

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
