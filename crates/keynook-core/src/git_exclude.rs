//! Keeps a file Keynook makes inside a repository out of git, through the repository's own
//! `info/exclude`. The project's .gitignore stays as it is.

use std::io::{self, Write};
use std::path::{Component, Path};

use crate::project::git_folder;

/// Lists `file` in its repository's `info/exclude`, so it can't be committed by accident. Does
/// nothing outside a repository, or when it is listed already.
pub fn exclude(file: &Path) -> io::Result<()> {
    let file = std::path::absolute(file)?;
    let Some(root) = file
        .ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
    else {
        return Ok(());
    };
    let Some(folder) = git_folder(&root.join(".git")) else {
        return Ok(());
    };
    let relative = file.strip_prefix(root).map_err(io::Error::other)?;
    let line = pattern(relative)?;
    let exclude = folder.join("info/exclude");
    let current = match std::fs::read(&exclude) {
        Ok(current) => current,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    if current
        .split(|byte| *byte == b'\n')
        .any(|listed| listed.strip_suffix(b"\r").unwrap_or(listed) == line.as_bytes())
    {
        return Ok(());
    }
    let separator = if current.is_empty() || current.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    std::fs::create_dir_all(folder.join("info"))?;
    // Added at the end, so what is there stays as it is, whatever its encoding.
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&exclude)?
        .write_all(format!("{separator}{line}\n").as_bytes())
}

/// The line that matches `relative` and nothing else, from the repository's top folder.
fn pattern(relative: &Path) -> io::Result<String> {
    let mut line = String::new();
    for part in relative.components() {
        let Component::Normal(part) = part else {
            continue;
        };
        let part = part
            .to_str()
            .filter(|part| !part.contains(['\n', '\r']))
            .ok_or_else(|| io::Error::other("git can't list a file by this name"))?;
        line.push('/');
        for character in part.chars() {
            if matches!(character, '\\' | '*' | '?' | '[') {
                line.push('\\');
            }
            line.push(character);
        }
    }
    // Git drops spaces at the end of a line unless they are escaped.
    let kept = line.trim_end_matches(' ').len();
    let spaces = line.len() - kept;
    line.truncate(kept);
    line.push_str(&"\\ ".repeat(spaces));
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_lists_the_file_where_git_reads_it() {
        let home = tempfile::tempdir().unwrap();
        let shared = home.path().join("app/.git");
        let own = shared.join("worktrees/fix");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("commondir"), "../..\n").unwrap();
        let worktree = home.path().join("app-fix");
        std::fs::create_dir_all(worktree.join("web")).unwrap();
        std::fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", own.display()),
        )
        .unwrap();
        for _ in 0..2 {
            exclude(&worktree.join("web/.env.qa")).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(shared.join("info/exclude")).unwrap(),
            "/web/.env.qa\n"
        );
    }

    #[test]
    fn what_the_list_holds_stays_byte_for_byte() {
        let home = tempfile::tempdir().unwrap();
        let info = home.path().join(".git/info");
        std::fs::create_dir_all(&info).unwrap();
        std::fs::write(info.join("exclude"), b"caf\xe9.txt").unwrap();
        exclude(&home.path().join(".env")).unwrap();
        assert_eq!(
            std::fs::read(info.join("exclude")).unwrap(),
            b"caf\xe9.txt\n/.env\n"
        );
    }

    #[test]
    fn a_list_that_cant_be_read_is_an_error_and_outside_git_is_not() {
        let home = tempfile::tempdir().unwrap();
        let repository = home.path().join("app");
        std::fs::create_dir_all(repository.join(".git/info/exclude")).unwrap();
        assert!(exclude(&repository.join(".env")).is_err());
        exclude(&home.path().join(".env")).unwrap();
    }

    #[test]
    fn characters_git_reads_as_patterns_are_escaped() {
        assert_eq!(
            pattern(Path::new("app [new]/keys*.env ")).unwrap(),
            "/app \\[new]/keys\\*.env\\ "
        );
    }
}
