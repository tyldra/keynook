//! An encrypted copy of everything Keynook holds, to restore on this or another computer.
//!
//! The file is in age's passphrase format (age-encryption.org/v1, one scrypt stanza), so
//! `age -d` opens it too, without Keynook. Inside is JSON: your keys with their values and
//! whether each is shared, every project environment's values, and what you set for each
//! project. Values leave the store only into this encrypted file.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{KeynookError, Result};
use crate::keynook::Keynook;
use crate::project::ProjectEntry;
use crate::store::read_all;
use crate::{KeyName, SecretValue};

/// What a backup holds. Its values are plain text, so it is never printed or logged; it only
/// goes into `encrypt`.
#[derive(Serialize, Deserialize)]
pub struct Contents {
    /// The format's version: 1.
    pub keynook_backup: u32,
    pub keys: Vec<SavedKey>,
    pub environment_values: Vec<SavedValue>,
    pub projects: Vec<ProjectEntry>,
}

#[derive(Serialize, Deserialize)]
pub struct SavedKey {
    pub name: KeyName,
    pub value: String,
    pub shared: bool,
}

/// A value in a project environment, under its place in the store.
#[derive(Serialize, Deserialize)]
pub struct SavedValue {
    /// `env.<project>.<environment>`, as `environment_scope` makes it.
    pub scope: String,
    pub name: KeyName,
    pub value: String,
}

/// Everything to back up, read from the store now.
pub fn collect(keynook: &Keynook) -> Result<Contents> {
    let listed = keynook.store.stored_names()?;
    let own: Vec<KeyName> = listed.iter().filter_map(|n| KeyName::new(n).ok()).collect();
    let shared = keynook.shared_keys().load();
    let keys = read_all(keynook.store.as_ref(), &own)?
        .into_iter()
        .filter_map(|(name, value)| {
            Some(SavedKey {
                shared: shared.contains(&name),
                value: value?.exposed().to_owned(),
                name,
            })
        })
        .collect();
    let mut environment_values = Vec::new();
    for item in &listed {
        let Some((scope, name)) = item
            .strip_prefix("env.")
            .and_then(|_| item.rsplit_once('.'))
        else {
            continue;
        };
        let Ok(name) = KeyName::new(name) else {
            continue;
        };
        if let Some(value) = keynook.store.within(scope).value(&name)? {
            environment_values.push(SavedValue {
                scope: scope.to_owned(),
                name,
                value: value.exposed().to_owned(),
            });
        }
    }
    let projects = keynook
        .projects()
        .all()
        .into_iter()
        .map(|(_, entry)| entry)
        .collect();
    Ok(Contents {
        keynook_backup: 1,
        keys,
        environment_values,
        projects,
    })
}

/// What a restore did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// Keys and environment values put back.
    pub added: usize,
    /// Already there with the same value.
    pub same: usize,
    /// There with another value, which was kept: their names.
    pub kept: Vec<String>,
    pub projects: usize,
    /// Whether the shared keys changed, so the session must follow.
    pub shared_changed: bool,
}

/// Puts a backup's keys, environment values, shared keys and projects back. Never replaces
/// a value that is there now: those are listed as kept.
pub fn restore(keynook: &Keynook, contents: &Contents) -> Result<Restored> {
    if contents.keynook_backup != 1 {
        return Err(KeynookError::new(
            "This backup is from a newer Keynook. Update Keynook, then restore it.",
        ));
    }
    let mut restored = Restored::default();
    let mut put = |store: &dyn crate::store::SecretStore,
                   label: String,
                   name: &KeyName,
                   value: &str|
     -> Result<()> {
        let value = SecretValue::new(value)
            .map_err(|error| KeynookError::new(format!("{label}: {error}")))?;
        match store.value(name)? {
            None => {
                store.set_value(&value, name)?;
                restored.added += 1;
            }
            Some(now) if now == value => restored.same += 1,
            Some(_) => restored.kept.push(label),
        }
        Ok(())
    };
    for key in &contents.keys {
        put(
            keynook.store.as_ref(),
            key.name.to_string(),
            &key.name,
            &key.value,
        )?;
    }
    for saved in &contents.environment_values {
        let environment = saved.scope.rsplit('.').next().unwrap_or_default();
        let store = keynook.store.within(&saved.scope);
        put(
            store.as_ref(),
            format!("{} in {environment}", saved.name),
            &saved.name,
            &saved.value,
        )?;
    }
    let file = keynook.shared_keys();
    let mut shared = file.load();
    let before = shared.len();
    shared.extend(
        contents
            .keys
            .iter()
            .filter(|k| k.shared)
            .map(|k| k.name.clone()),
    );
    if shared.len() != before {
        file.save(&shared)?;
        restored.shared_changed = true;
    }
    let book = keynook.projects();
    for entry in &contents.projects {
        if book.restore(entry)? {
            restored.projects += 1;
        }
    }
    keynook.refresh_shells()?;
    Ok(restored)
}

/// Writes an encrypted backup to `file`, readable only by you. Never replaces a file.
pub fn save(file: &Path, data: &[u8]) -> Result<()> {
    if file.exists() {
        return Err(KeynookError::new(format!(
            "{} already exists.",
            file.display()
        )));
    }
    crate::private_files::write_private(file, data)
        .map_err(|error| KeynookError::new(format!("Couldn't save {}: {error}", file.display())))
}

/// How hard scrypt works for a new backup: 2^18, about a second, as age itself picks.
pub const WORK_FACTOR: u8 = 18;
/// The most a backup may ask for when opened, so a crafted file can't hang Keynook.
const MAX_WORK_FACTOR: u8 = 22;

/// Encrypts `contents` with `passphrase` into an age file.
pub fn encrypt(contents: &Contents, passphrase: &str, work_factor: u8) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(contents)
        .map_err(|error| KeynookError::new(format!("Couldn't write the backup: {error}")))?;
    age::encrypt(&json, passphrase, work_factor)
}

/// Opens an age file made with `passphrase`.
pub fn decrypt(data: &[u8], passphrase: &str) -> Result<Contents> {
    let json = age::decrypt(data, passphrase)?;
    serde_json::from_slice(&json)
        .map_err(|_| KeynookError::new("That file isn't a Keynook backup."))
}

/// age's passphrase format, from the primitives it is built on. See
/// https://age-encryption.org/v1: a random file key, wrapped with a key scrypt derives from
/// the passphrase; a header MAC; then the payload in ChaCha20-Poly1305 chunks of 64 KiB.
mod age {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD_NO_PAD as BASE64;
    use chacha20poly1305::aead::{Aead, KeyInit};
    use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
    use hkdf::Hkdf;
    use hmac::{Hmac, Mac};
    use sha2_10::Sha256;

    use super::MAX_WORK_FACTOR;
    use crate::error::{KeynookError, Result};

    const INTRO: &str = "age-encryption.org/v1";
    const SALT_LABEL: &[u8] = b"age-encryption.org/v1/scrypt";
    const CHUNK: usize = 64 * 1024;
    const TAG: usize = 16;

    fn random<const N: usize>() -> Result<[u8; N]> {
        let mut bytes = [0u8; N];
        getrandom::fill(&mut bytes).map_err(|error| {
            KeynookError::new(format!("No randomness from the system: {error}"))
        })?;
        Ok(bytes)
    }

    fn wrapping_key(passphrase: &str, salt: &[u8], work_factor: u8) -> Result<[u8; 32]> {
        let params = scrypt::Params::new(work_factor, 8, 1, 32)
            .map_err(|_| KeynookError::new("The backup's work factor is out of range."))?;
        let mut labelled = SALT_LABEL.to_vec();
        labelled.extend_from_slice(salt);
        let mut key = [0u8; 32];
        scrypt::scrypt(passphrase.as_bytes(), &labelled, &params, &mut key)
            .map_err(|_| KeynookError::new("Couldn't derive the backup key."))?;
        Ok(key)
    }

    fn hkdf(salt: &[u8], label: &[u8], file_key: &[u8]) -> [u8; 32] {
        let mut out = [0u8; 32];
        Hkdf::<Sha256>::new(Some(salt), file_key)
            .expand(label, &mut out)
            .expect("32 bytes is a valid HKDF length");
        out
    }

    fn header_mac(file_key: &[u8], header: &[u8]) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&hkdf(&[], b"header", file_key))
            .expect("HMAC takes any key length");
        mac.update(header);
        mac
    }

    /// The nonce of chunk `index`: an 11-byte big-endian counter and the last-chunk flag.
    fn chunk_nonce(index: u64, last: bool) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[3..11].copy_from_slice(&index.to_be_bytes());
        nonce[11] = u8::from(last);
        nonce
    }

    fn wrong() -> KeynookError {
        KeynookError::new("Wrong passphrase, or not a Keynook backup.")
    }

    pub fn encrypt(plain: &[u8], passphrase: &str, work_factor: u8) -> Result<Vec<u8>> {
        let file_key: [u8; 16] = random()?;
        let salt: [u8; 16] = random()?;
        let wrap = ChaCha20Poly1305::new(Key::from_slice(&wrapping_key(
            passphrase,
            &salt,
            work_factor,
        )?));
        let body = wrap
            .encrypt(Nonce::from_slice(&[0u8; 12]), file_key.as_slice())
            .map_err(|_| KeynookError::new("Couldn't encrypt the backup."))?;
        let mut header = format!(
            "{INTRO}\n-> scrypt {} {work_factor}\n{}\n---",
            BASE64.encode(salt),
            BASE64.encode(&body)
        );
        let mac = header_mac(&file_key, header.as_bytes())
            .finalize()
            .into_bytes();
        header.push_str(&format!(" {}\n", BASE64.encode(mac)));
        let mut out = header.into_bytes();
        let nonce: [u8; 16] = random()?;
        out.extend_from_slice(&nonce);
        let payload = ChaCha20Poly1305::new(Key::from_slice(&hkdf(&nonce, b"payload", &file_key)));
        let chunks: Vec<&[u8]> = if plain.is_empty() {
            vec![&[]]
        } else {
            plain.chunks(CHUNK).collect()
        };
        for (index, chunk) in chunks.iter().enumerate() {
            let last = index + 1 == chunks.len();
            let nonce = chunk_nonce(index as u64, last);
            let sealed = payload
                .encrypt(Nonce::from_slice(&nonce), *chunk)
                .map_err(|_| KeynookError::new("Couldn't encrypt the backup."))?;
            out.extend_from_slice(&sealed);
        }
        Ok(out)
    }

    pub fn decrypt(data: &[u8], passphrase: &str) -> Result<Vec<u8>> {
        let not_age = || KeynookError::new("That file isn't an age-encrypted Keynook backup.");
        // The header is text up to the MAC line; the payload follows it.
        let mac_at = find(data, b"\n--- ").ok_or_else(not_age)?;
        let header = &data[..mac_at + 4];
        let rest = &data[mac_at + 5..];
        let end = rest.iter().position(|&b| b == b'\n').ok_or_else(not_age)?;
        let mac = BASE64.decode(&rest[..end]).map_err(|_| not_age())?;
        let payload = &rest[end + 1..];
        let text = std::str::from_utf8(header).map_err(|_| not_age())?;
        let mut lines = text.lines();
        if lines.next() != Some(INTRO) {
            return Err(not_age());
        }
        let stanza = lines.next().ok_or_else(not_age)?;
        let args: Vec<&str> = stanza.split(' ').collect();
        if args.len() != 4 || args[0] != "->" || args[1] != "scrypt" {
            return Err(KeynookError::new(
                "That age file isn't locked with a passphrase, so it isn't a Keynook backup.",
            ));
        }
        let salt = BASE64.decode(args[2]).map_err(|_| not_age())?;
        let work_factor: u8 = args[3].parse().map_err(|_| not_age())?;
        if salt.len() != 16 || work_factor > MAX_WORK_FACTOR {
            return Err(not_age());
        }
        let body = BASE64
            .decode(lines.next().ok_or_else(not_age)?)
            .map_err(|_| not_age())?;
        if lines.next() != Some("---") {
            return Err(not_age());
        }
        let wrap = ChaCha20Poly1305::new(Key::from_slice(&wrapping_key(
            passphrase,
            &salt,
            work_factor,
        )?));
        let file_key = wrap
            .decrypt(Nonce::from_slice(&[0u8; 12]), body.as_slice())
            .map_err(|_| wrong())?;
        if file_key.len() != 16 {
            return Err(not_age());
        }
        header_mac(&file_key, header)
            .verify_slice(&mac)
            .map_err(|_| not_age())?;
        if payload.len() < 16 {
            return Err(not_age());
        }
        let (nonce, sealed) = payload.split_at(16);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&hkdf(nonce, b"payload", &file_key)));
        let chunks: Vec<&[u8]> = sealed.chunks(CHUNK + TAG).collect();
        let mut plain = Vec::with_capacity(sealed.len());
        for (index, chunk) in chunks.iter().enumerate() {
            let last = index + 1 == chunks.len();
            let opened = cipher
                .decrypt(Nonce::from_slice(&chunk_nonce(index as u64, last)), *chunk)
                .map_err(|_| KeynookError::new("The backup is damaged."))?;
            plain.extend_from_slice(&opened);
        }
        Ok(plain)
    }

    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    #[cfg(test)]
    mod tests {
        use std::io::{Read, Write};

        use age::secrecy::SecretString;

        const PASS: &str = "correct horse battery";

        #[test]
        fn a_file_we_write_opens_with_age_itself() {
            for size in [0, 5, 64 * 1024, 64 * 1024 + 1, 200_000] {
                let plain: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
                let data = super::encrypt(&plain, PASS, 10).unwrap();
                let decryptor = age::Decryptor::new(&data[..]).unwrap();
                let identity = age::scrypt::Identity::new(SecretString::from(PASS.to_owned()));
                let mut reader = decryptor
                    .decrypt(std::iter::once(&identity as &dyn age::Identity))
                    .unwrap();
                let mut opened = Vec::new();
                reader.read_to_end(&mut opened).unwrap();
                assert_eq!(opened, plain, "{size} bytes");
            }
        }

        #[test]
        fn a_file_age_writes_opens_here() {
            let plain = b"{\"hello\":\"world\"}".repeat(5000);
            let encryptor =
                age::Encryptor::with_user_passphrase(SecretString::from(PASS.to_owned()));
            let mut data = Vec::new();
            let mut writer = encryptor.wrap_output(&mut data).unwrap();
            writer.write_all(&plain).unwrap();
            writer.finish().unwrap();
            assert_eq!(super::decrypt(&data, PASS).unwrap(), plain);
        }

        #[test]
        fn a_wrong_passphrase_or_a_changed_byte_opens_nothing() {
            let data = super::encrypt(b"secret stuff", PASS, 10).unwrap();
            assert!(super::decrypt(&data, "another passphrase").is_err());
            let mut changed = data.clone();
            let last = changed.len() - 1;
            changed[last] ^= 1;
            assert!(super::decrypt(&changed, PASS).is_err());
            let mut header = data;
            header[30] ^= 1;
            assert!(super::decrypt(&header, PASS).is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::approval::{Approval, FixedApprover};
    use crate::paths::KeynookEnvironment;
    use crate::project::{EnvName, Project};
    use crate::store::MemoryStore;

    fn keynook(home: &Path, store: MemoryStore) -> Keynook {
        Keynook {
            environment: KeynookEnvironment::new(|_| None, home.to_owned()),
            store: Arc::new(store),
            approver: Arc::new(FixedApprover(Approval::Approved)),
            store_name: "test store",
        }
    }

    #[test]
    fn everything_comes_back_on_another_computer() {
        let old = tempfile::tempdir().unwrap();
        let root = old.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let k = keynook(
            old.path(),
            MemoryStore::with(&[
                ("OPENAI_API_KEY", "sk-own-123456"),
                ("GH_TOKEN", "ghp_123456"),
            ]),
        );
        let mut shared = k.shared_keys().load();
        shared.insert(KeyName::new("GH_TOKEN").unwrap());
        k.shared_keys().save(&shared).unwrap();
        let project = Project::find(&root);
        let prod = EnvName::new("prod").unwrap();
        let url = KeyName::new("DATABASE_URL").unwrap();
        k.add_to_environment(
            &project,
            &prod,
            &url,
            &SecretValue::new("postgres://prod").unwrap(),
            false,
        )
        .unwrap();
        k.switch_environment(&project, &prod).unwrap();
        let data = encrypt(&collect(&k).unwrap(), "a long passphrase", 10).unwrap();
        assert!(
            !String::from_utf8_lossy(&data).contains("sk-own"),
            "no value is readable in the file"
        );

        let new = tempfile::tempdir().unwrap();
        let fresh = keynook(
            new.path(),
            MemoryStore::with(&[("GH_TOKEN", "ghp_changed")]),
        );
        let restored = restore(&fresh, &decrypt(&data, "a long passphrase").unwrap()).unwrap();
        assert_eq!(restored.added, 2);
        assert_eq!(
            restored.kept,
            vec!["GH_TOKEN".to_owned()],
            "a value there now stays"
        );
        assert!(restored.shared_changed);
        assert_eq!(restored.projects, 1);
        assert_eq!(
            fresh
                .value(&KeyName::new("OPENAI_API_KEY").unwrap())
                .unwrap()
                .unwrap()
                .exposed(),
            "sk-own-123456"
        );
        let plan = fresh.plan(&project).unwrap();
        assert_eq!(
            plan.environment,
            Some(prod),
            "the project's environment is back, and current"
        );
        let values = fresh.values(&plan).unwrap();
        assert_eq!(values[0].1.exposed(), "postgres://prod");
    }
}
