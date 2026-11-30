use std::fs;
use std::io;
use std::path::Path;

/// Makes `directory` exist and be readable only by its owner: created as 0700, and tightened to
/// 0700 when it already exists with access for the group or others. On Windows, a folder under
/// the user's profile is private already.
pub(crate) fn make_private_directory(directory: &Path) -> io::Result<()> {
    if !directory.exists() {
        fs::create_dir_all(directory)?;
        return set_mode(directory, 0o700);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = fs::symlink_metadata(directory)?;
        if metadata.is_dir() && metadata.permissions().mode() & 0o077 != 0 {
            return set_mode(directory, 0o700);
        }
    }
    Ok(())
}

/// Writes `contents` to `file` through a temporary file and a rename, so a reader never sees
/// half of it, readable only by its owner.
pub(crate) fn write_private(file: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        make_private_directory(parent)?;
    }
    let temporary = file.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, contents)?;
    set_mode(&temporary, 0o600)?;
    fs::rename(&temporary, file).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

#[cfg(unix)]
pub(crate) fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
pub(crate) fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}
