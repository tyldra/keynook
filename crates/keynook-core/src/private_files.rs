use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Makes `directory`, one of Keynook's own, exist and be readable only by its owner: created as
/// 0700, and tightened to 0700 when it already exists with access for the group or others. On
/// Windows, a folder under the user's profile is private already.
pub(crate) fn make_private_directory(directory: &Path) -> io::Result<()> {
    create_missing(directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = fs::symlink_metadata(directory)?;
        if metadata.is_dir() && metadata.permissions().mode() & 0o077 != 0 {
            return fs::set_permissions(directory, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// Creates `directory` and what is missing above it, readable only by their owner. One that is
/// there keeps its permissions.
fn create_missing(directory: &Path) -> io::Result<()> {
    // The parent of a bare file name: the current folder.
    if directory.as_os_str().is_empty() {
        return Ok(());
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)
}

/// Writes `contents` to `file` in Keynook's own folder, which it keeps private too.
pub(crate) fn write_private(file: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        make_private_directory(parent)?;
    }
    replace(file, contents)
}

/// Writes `contents` to `file` in a folder a person chose, such as a project or Downloads,
/// whose permissions stay as they are.
pub(crate) fn write_private_to(file: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        create_missing(parent)?;
    }
    replace(file, contents)
}

/// Puts `contents` at `file` through a temporary file and a rename, so a reader never sees half
/// of it. The temporary file is readable only by its owner before it holds anything, and goes
/// when a step fails.
fn replace(file: &Path, contents: &[u8]) -> io::Result<()> {
    let (temporary, mut writer) = create_temporary(file)?;
    let written = writer
        .write_all(contents)
        .and_then(|()| allow_unsupported(writer.sync_all()))
        .and_then(|()| {
            drop(writer);
            fs::rename(&temporary, file)
        });
    written.inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// Some file systems, such as a network share on a Mac, can't be told to flush. The contents are
/// written all the same.
fn allow_unsupported(flushed: io::Result<()>) -> io::Result<()> {
    #[cfg(unix)]
    if let Err(error) = &flushed
        && matches!(
            error.raw_os_error(),
            Some(libc::ENOTSUP | libc::ENOSYS | libc::EINVAL)
        )
    {
        return Ok(());
    }
    flushed
}

/// A new, empty file beside `file`. It never opens one that is there, or follows a link.
fn create_temporary(file: &Path) -> io::Result<(PathBuf, fs::File)> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = file
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    loop {
        let mut temporary = name.to_owned();
        temporary.push(format!(
            ".tmp-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let temporary = file.with_file_name(temporary);
        match options.open(&temporary) {
            Ok(writer) => return Ok((temporary, writer)),
            // Left by a process that had this number before.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn folder_with_mode(mode: u32) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode)).unwrap();
        folder
    }

    #[test]
    fn a_chosen_folder_keeps_its_permissions_and_keynooks_own_is_tightened() {
        let folder = folder_with_mode(0o755);
        let file = folder.path().join("keys.env");
        write_private_to(&file, b"A").unwrap();
        assert_eq!((mode(folder.path()), mode(&file)), (0o755, 0o600));
        write_private(&file, b"B").unwrap();
        assert_eq!((mode(folder.path()), mode(&file)), (0o700, 0o600));
        assert_eq!(fs::read(&file).unwrap(), b"B");

        let made = folder.path().join("a/b/keys.env");
        write_private_to(&made, b"A").unwrap();
        assert_eq!(mode(&folder.path().join("a")), 0o700);
    }

    #[test]
    fn a_bare_file_name_has_the_current_folder() {
        create_missing(Path::new("backup.age").parent().unwrap()).unwrap();
    }

    #[test]
    fn a_link_planted_at_a_temporary_name_is_not_followed() {
        let folder = folder_with_mode(0o700);
        let theirs = folder.path().join("theirs");
        fs::write(&theirs, "theirs").unwrap();
        let file = folder.path().join("settings.json");
        let id = std::process::id();
        let planted = folder.path().join(format!("settings.tmp-{id}"));
        std::os::unix::fs::symlink(&theirs, planted).unwrap();
        for count in 0..50 {
            let planted = folder
                .path()
                .join(format!("settings.json.tmp-{id}-{count}"));
            std::os::unix::fs::symlink(&theirs, planted).unwrap();
        }
        write_private(&file, b"secret").unwrap();
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "theirs");
        assert_eq!(fs::read(&file).unwrap(), b"secret");
    }

    #[test]
    fn a_file_system_that_cant_flush_still_gets_the_file() {
        let flushed = |code| allow_unsupported(Err(io::Error::from_raw_os_error(code)));
        assert!(flushed(libc::ENOTSUP).is_ok());
        assert!(flushed(libc::EINVAL).is_ok());
        assert!(flushed(libc::EIO).is_err());
        assert!(flushed(libc::ENOSPC).is_err());
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let folder = folder_with_mode(0o700);
        let taken = folder.path().join("taken");
        fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(write_private(&taken, b"secret").is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
