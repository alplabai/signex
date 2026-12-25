//! The move a rename does: never onto another file, and through a temporary
//! name when only the letter case changes.

use std::path::{Path, PathBuf};

use crate::app::path_ops::RenameIoError;
use crate::app::state::scope::{CaseFold, path_key_with};

/// Undo a move: `to` back to `from`, never replacing a file that appeared at
/// `from` meanwhile (#3750).
pub(super) fn move_back(to: &Path, from: &Path) -> Result<(), String> {
    crate::io_ports::move_no_replace(to, from).map_err(|e| e.to_string())
}

/// Move without replacing anything at the destination, a dangling link
/// included, also one that appears after any check (#3750). On a
/// case-insensitive volume a case-only rename finds itself at the
/// destination; that is the same file, not a collision, so it moves through
/// a temporary name (#1832).
pub(super) fn move_file(from: &Path, to: &Path) -> Result<(), RenameIoError> {
    match crate::io_ports::move_no_replace(from, to) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
            return Err(RenameIoError::Os(e.to_string()));
        }
        Err(_) => {}
    }
    if !is_case_only_rename_of_same_file(from, to) {
        return Err(RenameIoError::TargetExists);
    }
    move_via_temp_name(from, to)
}

/// Do `from` and `to` differ only in letter case and name the same file on
/// disk under one stored name? File identity is required, not just the folded
/// name, so a distinct file whose name folds the same (a case-sensitive
/// volume) is still a collision. Identity alone also holds for two hard links
/// to one file, so the folder must not list `to`'s spelling as an entry of
/// its own: a case-insensitive volume lists only the stored spelling, while a
/// hard link is listed under its own name. An identity or listing that cannot
/// be read counts as different.
fn is_case_only_rename_of_same_file(from: &Path, to: &Path) -> bool {
    let (Some(from_name), Some(to_name)) = (from.file_name(), to.file_name()) else {
        return false;
    };
    let fold = CaseFold::from_probe(true);
    let folded = |name: &std::ffi::OsStr| path_key_with(Path::new(name), fold);
    from.parent() == to.parent()
        && from_name != to_name
        && folded(from_name) == folded(to_name)
        && same_file::is_same_file(from, to).unwrap_or(false)
        && !folder_lists_name(to)
}

/// Whether `path`'s folder holds an entry spelled exactly as `path`'s file
/// name. A folder that cannot be listed answers yes, so the caller refuses.
fn folder_lists_name(path: &Path) -> bool {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return true;
    };
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let Ok(mut entries) = std::fs::read_dir(folder) else {
        return true;
    };
    // An entry that cannot be read might be `name`, so it counts as a match.
    entries.any(|entry| match entry {
        Ok(entry) => entry.file_name() == name,
        Err(_) => true,
    })
}

/// Move `from` to a fresh name beside it, then onto `to`, so a filesystem that
/// treats the two names as one still records the new spelling. A second step
/// that fails puts the file back under `from`. No step replaces a file that
/// appeared at its destination meanwhile (#3750).
fn move_via_temp_name(from: &Path, to: &Path) -> Result<(), RenameIoError> {
    move_via_temp_name_with(from, to, crate::io_ports::move_no_replace)
}

/// [`move_via_temp_name`] with every step done by `move_no_replace`, so a
/// test can fail one step (write-ledger E4 item 8).
pub(super) fn move_via_temp_name_with(
    from: &Path,
    to: &Path,
    mut move_no_replace: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), RenameIoError> {
    let os = |e: std::io::Error| RenameIoError::Os(e.to_string());
    let temp = unused_sibling_name(from).ok_or_else(|| {
        RenameIoError::Os("no free temporary name for a case-only rename".to_string())
    })?;
    move_no_replace(from, &temp).map_err(os)?;
    if let Err(e) = move_no_replace(&temp, to) {
        let back = move_no_replace(&temp, from).map_or_else(
            |b| format!("; it is left at {} ({b})", temp.display()),
            |()| String::new(),
        );
        return Err(RenameIoError::Os(format!("{e}{back}")));
    }
    Ok(())
}

/// A name beside `path` that nothing occupies, for the middle step of a
/// case-only rename.
fn unused_sibling_name(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy();
    (0..100u32)
        .map(|n| path.with_file_name(format!(".{name}.rename-{}-{n}", std::process::id())))
        .find(|candidate| matches!(candidate.try_exists(), Ok(false)))
}

#[cfg(test)]
mod tests {
    use super::move_file;

    /// #3750: a dangling link at the destination is something there. The
    /// move is refused and both names stay as they were; `exists()` read
    /// the link as free and the rename replaced it.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_at_the_destination_is_never_replaced() {
        let dir = tempfile::tempdir().expect("temp dir");
        let from = dir.path().join("a.snxsch");
        let to = dir.path().join("b.snxsch");
        std::fs::write(&from, "mine").expect("write");
        std::os::unix::fs::symlink(dir.path().join("gone.snxsch"), &to).expect("link");

        let moved = move_file(&from, &to);

        assert_eq!(
            moved,
            Err(crate::app::path_ops::RenameIoError::TargetExists)
        );
        assert_eq!(std::fs::read(&from).expect("still there"), b"mine");
        let meta = std::fs::symlink_metadata(&to).expect("the link");
        assert!(meta.file_type().is_symlink(), "the link was replaced");
    }

    /// A free destination still takes the file, under one name.
    #[test]
    fn a_free_destination_takes_the_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let from = dir.path().join("a.snxsch");
        let to = dir.path().join("b.snxsch");
        std::fs::write(&from, "mine").expect("write");

        move_file(&from, &to).expect("moved");

        assert!(!from.exists());
        assert_eq!(std::fs::read(&to).expect("moved"), b"mine");
    }
}
