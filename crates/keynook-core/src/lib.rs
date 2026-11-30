//! Keynook's rules and adapters: key names and values, where each key goes, the registry,
//! the files keys come from and go to, projects and profiles, and the vault that keeps the
//! secret store, the registry and the session in step. The system pieces (the secret store,
//! the session environment, the login item) sit behind traits, so the rules run in tests
//! without touching the system.

pub mod apps_profile;
pub mod doctor;
pub mod dotenv;
pub mod env_format;
pub mod error;
pub mod import;
pub mod key_file;
pub mod key_name;
pub mod memory;
pub mod paths;
pub mod plain_text_scan;
pub mod platform;
pub mod preferences;
mod private_files;
pub mod profile_book;
pub mod project;
pub mod quoting;
pub mod registry;
pub mod remote_config;
pub mod scope;
pub mod secret;
pub mod shell;
pub mod updates;
pub mod vault;

pub use error::KeynookError;
pub use key_name::{KeyName, KeyNameError};
pub use scope::KeyScope;
pub use secret::{SecretValue, SecretValueError, ValueHint};
pub use vault::{KeyStatus, Publication, SessionState, Stored, Vault};
