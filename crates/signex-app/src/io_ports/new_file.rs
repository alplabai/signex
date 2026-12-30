//! Creating a file, or moving one to a new name, without ever replacing what
//! is there (#3750): the one home of "create, never replace", so no caller
//! checks a path and then writes or renames over it. A file, a folder or a
//! link at the name (a dangling one included) refuses the step with
//! [`io::ErrorKind::AlreadyExists`], also when it appeared after any earlier
//! check. A new file lands whole or not at all. A folder path is made level
//! by level and reports the levels this call made ([`create_folders`],
//! #3581), so a failed creation takes back only its own folders.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Blocking: write `bytes` to `path` unless something is there. With
/// `create_parents` a missing folder is made first (an export into a new
/// folder); without it a missing folder fails with `NotFound` and nothing is
/// created (a table of contents beside a root sheet whose folder went away).
pub(crate) fn write_new(path: &Path, bytes: &[u8], create_parents: bool) -> io::Result<()> {
    if create_parents {
        return signex_types::atomic_io::atomic_write_new(path, bytes);
    }
    create_noclobber(path, |file| io::Write::write_all(file, bytes))
}

/// Blocking: make the folder `dir` and every missing folder above it, one
/// level at a time, and push each folder this call made onto `made`,
/// shallowest first, as soon as it is made (#3581). A level that is already
/// a folder, or that another writer makes meanwhile, is not this call's and
/// is not pushed. A failure stops at its level; the folders made before it
/// stay in `made`, so the caller can take them back.
pub(crate) fn create_folders(dir: &Path, made: &mut Vec<PathBuf>) -> io::Result<()> {
    let missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|level| !level.as_os_str().is_empty() && !level.is_dir())
        .collect();
    for level in missing.into_iter().rev() {
        match std::fs::create_dir(level) {
            Ok(()) => made.push(level.to_path_buf()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && level.is_dir() => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Blocking: fill a temp file next to `dest` through `fill`, flush it to
/// disk, then give it the name `dest` only if nothing is there. The folder
/// must exist. A failed `fill` drops the temp file, so no partial `dest` is
/// ever seen; the new name is flushed with its folder.
pub(crate) fn create_noclobber(
    dest: &Path,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let dir = parent_or_here(dest);
    let mut tmp = temp_beside(dir)?;
    fill(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(dest).map_err(|e| {
        if e.error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("destination already exists: {}", dest.display()),
            )
        } else {
            e.error
        }
    })?;
    sync_dir(dir);
    Ok(())
}

/// An empty temp file in `dir`, removed when dropped. It becomes a project
/// file, so it gets the permissions of any new file (the umask applies), not
/// a temp file's private ones.
fn temp_beside(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".signex-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    builder.tempfile_in(dir)
}

/// Blocking: move `from` to `to` without replacing anything at `to`. A hard
/// link is made first (it fails when anything is at `to`), then the old name
/// is dropped; when it cannot be, the new name is taken back and the move
/// fails, so a refused move leaves one name. Where hard links are not to be
/// had (a folder, a file system without them) the rename is used, refused
/// when anything is at `to`; only that fallback keeps a window between the
/// look and the rename. For tests only since the recovery copies moved behind
/// `RecoveryStore`: they hold its reasons against this move's.
#[cfg(test)]
pub(crate) fn move_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            if let Err(e) = std::fs::remove_file(from) {
                if std::fs::remove_file(to).is_ok() {
                    return Err(e);
                }
                // Neither name could go: the content is under both.
                crate::diagnostics::log_warning(format!(
                    "{e}: {} now also exists as {}",
                    from.display(),
                    to.display()
                ));
            }
            sync_dir(parent_or_here(to));
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(e),
        Err(_) => {
            match std::fs::symlink_metadata(to) {
                Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            std::fs::rename(from, to)
        }
    }
}

/// Blocking: move `from` to the first of `slots` nothing holds, never
/// replacing one; where it went, or `Ok(None)` when `from` is not there.
/// Each slot is claimed by creating it exclusively (a slot taken meanwhile,
/// a dangling link included, is skipped), then `from` is renamed over its
/// own claim; a rename that fails gives the claim back. Any failure other
/// than a taken slot stops the search with its own error; with every slot
/// taken the error is [`io::ErrorKind::AlreadyExists`], for the caller to
/// word.
pub(crate) fn move_to_free_slot(
    from: &Path,
    slots: impl IntoIterator<Item = PathBuf>,
) -> io::Result<Option<PathBuf>> {
    for slot in slots {
        let claimed = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&slot);
        match claimed {
            Ok(claim) => drop(claim),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return absent_or(from, e),
            Err(e) => return Err(e),
        }
        let Err(e) = std::fs::rename(from, &slot) else {
            sync_dir(parent_or_here(&slot));
            return Ok(Some(slot));
        };
        if let Err(cleanup) = std::fs::remove_file(&slot) {
            crate::diagnostics::log_warning(format!(
                "{cleanup}: could not remove the unused claim {}",
                slot.display()
            ));
        }
        if e.kind() == io::ErrorKind::NotFound {
            return absent_or(from, e);
        }
        return Err(e);
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// `Ok(None)` when `from` is not there, else `error`.
fn absent_or(from: &Path, error: io::Error) -> io::Result<Option<PathBuf>> {
    match std::fs::symlink_metadata(from) {
        Err(missing) if missing.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(error),
    }
}

fn parent_or_here(path: &Path) -> &Path {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Flush the folder `dir`, so a new name in it survives a crash. Unix only:
/// Windows cannot open a folder this way. Best effort: the bytes are on disk.
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    {
        use crate::ignore::IgnoreResult;
        if let Ok(folder) = File::open(dir) {
            folder
                .sync_all()
                .ignore("the bytes are on disk; flushing the folder is best effort");
        }
    }
    #[cfg(not(unix))]
    {
        _ = dir;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dangling link at the new name is something there: never replaced.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("taken");
        std::os::unix::fs::symlink(dir.path().join("gone"), &link).unwrap();
        let from = dir.path().join("from");
        std::fs::write(&from, "mine").unwrap();

        let write = write_new(&link, b"x", false).unwrap_err();
        let write_parents = write_new(&link, b"x", true).unwrap_err();
        let moved = move_no_replace(&from, &link).unwrap_err();

        for error in [write, write_parents, moved] {
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
        }
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read(&from).unwrap(), b"mine");
    }

    /// The first free slot takes the file; a taken one is skipped.
    #[test]
    fn a_move_takes_the_first_free_slot() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("live");
        std::fs::write(&from, "live").unwrap();
        let slots: Vec<PathBuf> = (1..=3)
            .map(|n| dir.path().join(format!("bak{n}")))
            .collect();
        std::fs::write(&slots[0], "older").unwrap();

        let moved = move_to_free_slot(&from, slots.clone()).unwrap();

        assert_eq!(moved.as_deref(), Some(slots[1].as_path()));
        assert_eq!(std::fs::read(&slots[0]).unwrap(), b"older");
        assert_eq!(std::fs::read(&slots[1]).unwrap(), b"live");
        assert!(!from.exists());
        assert_eq!(move_to_free_slot(&from, slots).unwrap(), None);
    }

    /// A new file gets the permissions any new file in the folder gets, not
    /// a temp file's private 0600, so a teammate can read it.
    #[cfg(unix)]
    #[test]
    fn a_new_file_gets_the_permissions_of_any_new_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain");
        std::fs::File::create(&plain).unwrap();
        let expected = std::fs::metadata(&plain).unwrap().permissions().mode() & 0o777;
        let new = dir.path().join("new.snxsch");
        let filled = dir.path().join("filled.snxsch");

        write_new(&new, b"x", false).unwrap();
        create_noclobber(&filled, |file| io::Write::write_all(file, b"x")).unwrap();

        for path in [new, filled] {
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, expected, "{}", path.display());
        }
    }

    /// #3581: only the levels this call made are reported, shallowest first;
    /// a folder that was there is not.
    #[test]
    fn create_folders_reports_only_the_levels_it_made() {
        let dir = tempfile::tempdir().unwrap();
        let theirs = dir.path().join("sheets");
        std::fs::create_dir(&theirs).unwrap();
        let deep = theirs.join("power").join("rails");
        let mut made = Vec::new();

        create_folders(&deep, &mut made).unwrap();

        assert!(deep.is_dir());
        assert_eq!(made, vec![theirs.join("power"), deep.clone()]);
        let mut again = Vec::new();
        create_folders(&deep, &mut again).unwrap();
        assert!(again.is_empty(), "nothing new was made: {again:?}");
    }

    /// A file on the path stops the create with an error and reports nothing.
    #[test]
    fn create_folders_stops_at_a_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("blocked"), b"a file").unwrap();
        let mut made = Vec::new();

        let refused = create_folders(&dir.path().join("blocked").join("inner"), &mut made);

        assert!(refused.is_err());
        assert!(made.is_empty(), "{made:?}");
    }

    /// Without `create_parents` a missing folder is refused, not made.
    #[test]
    fn a_missing_folder_is_not_made_without_create_parents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gone").join("toc.snxsch");

        assert!(write_new(&path, b"x", false).is_err());
        assert!(!dir.path().join("gone").exists());
    }
}
