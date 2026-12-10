//! Keynook's rules: keys in the system's secret store, projects found from the folder a
//! command runs in, and approval before a project reads its keys. The system pieces sit
//! behind traits, so the rules run in tests without touching the system.

pub mod approval;
pub mod backup;
pub mod dotenv;
pub mod env_files;
pub mod error;
pub mod grants;
pub mod key_name;
pub mod keynook;
pub mod legacy;
pub mod mask;
pub mod needs;
pub mod paths;
pub mod platform;
mod private_files;
pub mod project;
pub mod remote_config;
pub mod scan;
pub mod secret;
pub mod settings;
pub mod shared;
pub mod shells;
pub mod skills;
pub mod store;
pub mod updates;
pub mod upgrade;

pub use error::KeynookError;
pub use key_name::{KeyName, KeyNameError};
pub use keynook::{Access, Keynook, NeedState, Plan};
pub use secret::{SecretValue, SecretValueError, ValueHint};
