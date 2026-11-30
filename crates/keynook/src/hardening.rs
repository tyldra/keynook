//! Settings that keep values held in this process from being written to disk by the system.
//! `keynook run` puts the original settings back before it starts the command, so the command
//! runs as if Keynook weren't there.
#![allow(unsafe_code)]

#[cfg(unix)]
mod unix {
    use std::sync::Mutex;

    static SAVED: Mutex<Option<(libc::rlimit, libc::mode_t)>> = Mutex::new(None);

    /// No core dump, which would hold every value read so far, and no file anyone else can read.
    pub fn apply() {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit writes only to the struct passed by reference for the call.
        if unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) } != 0 {
            return;
        }
        let no_core = libc::rlimit {
            rlim_cur: 0,
            rlim_max: limit.rlim_max,
        };
        // SAFETY: setrlimit only reads the struct passed by reference for the call.
        unsafe { libc::setrlimit(libc::RLIMIT_CORE, &no_core) };
        // SAFETY: umask has no memory effects; it returns the previous mask.
        let mask = unsafe { libc::umask(0o077) };
        if let Ok(mut saved) = SAVED.lock() {
            *saved = Some((limit, mask));
        }
    }

    /// Puts back the core dump limit and file mask the process started with.
    pub fn restore() {
        let Some((limit, mask)) = SAVED.lock().ok().and_then(|saved| *saved) else {
            return;
        };
        // SAFETY: as in apply.
        unsafe {
            libc::setrlimit(libc::RLIMIT_CORE, &limit);
            libc::umask(mask);
        }
    }
}

#[cfg(unix)]
pub use unix::{apply, restore};

/// Windows writes no core files, and a user's files are private by their folder's permissions.
#[cfg(not(unix))]
pub fn apply() {}

#[cfg(not(unix))]
pub fn restore() {}
