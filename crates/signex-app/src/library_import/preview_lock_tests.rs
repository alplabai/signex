//! #3246: how a sweep reads a staged preview's lock file, and what it does
//! with what it reads. The lock errors of an NFS mount cannot be made in a
//! test, so they are handed in: through the error mapping, and through the
//! sweep's owner reader ([`sweep_stale_with`]).

use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::preview_lock::{
    Owner, PreviewLock, lock_path_for, owner_after_open_error, owner_after_try_lock, owner_of,
};
use super::staging::{OwnerOf, STAGING_MARK, stale_cutoff, sweep_stale_with};
use super::staging_tests::{LONG_AGO, age};

/// What a Linux NFS client answers a lock on a read-only descriptor.
#[cfg(unix)]
fn bad_descriptor() -> io::Error {
    io::Error::from_raw_os_error(libc::EBADF)
}

/// What a lock gets while the lock service is down (`ENOLCK`), standing
/// for every lock error but the NFS refusal.
fn lock_service_down() -> io::Error {
    #[cfg(unix)]
    {
        io::Error::from_raw_os_error(libc::ENOLCK)
    }
    #[cfg(not(unix))]
    {
        io::Error::other("no locks available")
    }
}

/// The owner of `staging` when its lock fails with `error` (no holder).
fn lock_failed(staging: &Path, error: io::Error) -> Owner {
    let path = lock_path_for(staging);
    let file = open_lock_file(&path);
    owner_after_try_lock(Err(TryLockError::Error(error)), path, file)
}

/// The lock file at `path`, open for reading and writing.
fn open_lock_file(path: &Path) -> File {
    File::options().read(true).write(true).open(path).unwrap()
}

/// The owner the open error `kind` gives a lock file that is `readable`.
fn after_open(kind: ErrorKind, readable: bool) -> Owner {
    owner_after_open_error(&io::Error::from(kind), || readable)
}

/// The owner of `staging` when the NFS client refuses its lock (no holder).
#[cfg(unix)]
fn nfs_refused(staging: &Path) -> Owner {
    lock_failed(staging, bad_descriptor())
}

/// A preview a crash left in `root`: a folder holding a file, its lock
/// file beside it, both last changed two hours ago.
fn crashed_preview(root: &Path, name: &str) -> PathBuf {
    let folder = root.join(format!(".{name}{STAGING_MARK}0001"));
    std::fs::create_dir_all(folder.join("symbols")).unwrap();
    std::fs::write(folder.join("symbols").join("R.snxsym"), "x").unwrap();
    std::fs::write(lock_path_for(&folder), "").unwrap();
    age(&folder, LONG_AGO);
    age(&lock_path_for(&folder), LONG_AGO);
    folder
}

/// A lock file two hours old whose folder is gone.
fn orphan_lock(root: &Path) -> PathBuf {
    let lock = lock_path_for(&root.join(format!(".Caps{STAGING_MARK}0002")));
    std::fs::write(&lock, "").unwrap();
    age(&lock, LONG_AGO);
    lock
}

/// A sweep of `root` started now, reading owners with `owner`.
fn sweep(root: &Path, owner: OwnerOf<'_>) -> usize {
    let cutoff = stale_cutoff(SystemTime::now());
    sweep_stale_with(&[root.to_path_buf()], cutoff, owner)
}

/// `preview` and its lock file are still there.
fn whole(preview: &Path) -> bool {
    preview.join("symbols").join("R.snxsym").is_file() && lock_path_for(preview).is_file()
}

#[test]
fn a_lock_file_this_account_cannot_open_stays_alive() {
    let refused = ErrorKind::PermissionDenied;
    assert!(matches!(after_open(refused, false), Owner::Alive));
    assert!(matches!(after_open(refused, true), Owner::Alive));
}

#[test]
fn a_missing_lock_file_leaves_the_age_to_decide() {
    let missing = ErrorKind::NotFound;
    assert!(matches!(after_open(missing, false), Owner::Unknown));
}

#[test]
fn a_readable_lock_file_on_a_read_only_file_system_is_read_only() {
    let read_only = ErrorKind::ReadOnlyFilesystem;
    assert!(matches!(after_open(read_only, true), Owner::ReadOnly));
    assert!(
        matches!(after_open(read_only, false), Owner::Alive),
        "one this account cannot read either stays alive"
    );
}

#[test]
fn only_a_holder_keeps_an_opened_lock_alive_and_its_file_is_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("held.lock");
    std::fs::write(&path, "").unwrap();
    let file = open_lock_file(&path);
    let owner = owner_after_try_lock(Err(TryLockError::WouldBlock), path.clone(), file);
    assert!(matches!(owner, Owner::Alive), "{owner:?}");
    drop(owner);
    assert!(path.is_file(), "the holder's lock file stays");
}

#[cfg(unix)]
#[test]
fn the_nfs_refusal_of_a_lock_is_not_alive() {
    let dir = tempfile::tempdir().unwrap();
    let staging = dir.path().join(format!(".Passives{STAGING_MARK}0001"));
    std::fs::write(lock_path_for(&staging), "").unwrap();
    let owner = nfs_refused(&staging);
    assert!(matches!(owner, Owner::Untold(_)), "{owner:?}");
    drop(owner);
    assert!(
        !lock_path_for(&staging).exists(),
        "dropping it removes the lock file"
    );
}

#[test]
fn a_held_lock_reads_alive_and_an_unheld_one_gone() {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join(format!(".Passives{STAGING_MARK}0001"));
    let lock = PreviewLock::take(&live).unwrap();
    assert!(matches!(owner_of(&live), Owner::Alive));
    assert!(lock_path_for(&live).is_file(), "reading it removes nothing");
    lock.release();
    let crashed = dir.path().join(format!(".Caps{STAGING_MARK}0002"));
    std::fs::write(lock_path_for(&crashed), "").unwrap();
    assert!(matches!(owner_of(&crashed), Owner::Gone(_)));
}

/// Caner (2026-11-29): any lock error but the NFS refusal, a lock service
/// that is down included, keeps the preview alive and its lock file.
#[test]
fn a_lock_that_fails_while_the_lock_service_is_down_stays_alive() {
    let dir = tempfile::tempdir().unwrap();
    let staging = dir.path().join(format!(".Passives{STAGING_MARK}0001"));
    std::fs::write(lock_path_for(&staging), "").unwrap();
    let owner = lock_failed(&staging, lock_service_down());
    assert!(matches!(owner, Owner::Alive), "{owner:?}");
    drop(owner);
    assert!(lock_path_for(&staging).is_file(), "its lock file stays");
}

/// Caner (2026-11-29): a crashed-looking preview whose lock fails while
/// the lock service is down is never swept, however old.
#[test]
fn a_preview_whose_lock_fails_while_the_lock_service_is_down_is_never_swept() {
    let dir = tempfile::tempdir().unwrap();
    let folder = crashed_preview(dir.path(), "Passives");
    let orphan = orphan_lock(dir.path());
    let mut down = |staging: &Path| lock_failed(staging, lock_service_down());
    assert_eq!(sweep(dir.path(), &mut down), 0);
    assert!(whole(&folder) && orphan.is_file());
}

/// Caner (2026-11-29): a preview whose lock file this account cannot open
/// is never swept, however old, and neither is its lock file.
#[test]
fn a_preview_whose_lock_cannot_be_opened_is_never_swept() {
    let dir = tempfile::tempdir().unwrap();
    let folder = crashed_preview(dir.path(), "Passives");
    let orphan = orphan_lock(dir.path());
    let mut refused = |_: &Path| after_open(ErrorKind::PermissionDenied, false);
    assert_eq!(sweep(dir.path(), &mut refused), 0);
    assert!(whole(&folder) && orphan.is_file());
}

/// #3246: on a read-only file system nothing is tried, sweep after sweep:
/// the preview and every lock file stay, and the count stays at zero.
#[test]
fn a_read_only_file_system_is_left_alone_on_every_sweep() {
    let dir = tempfile::tempdir().unwrap();
    let folder = crashed_preview(dir.path(), "Passives");
    let orphan = orphan_lock(dir.path());
    let mut asked = 0;
    let mut read_only = |_: &Path| {
        asked += 1;
        after_open(ErrorKind::ReadOnlyFilesystem, true)
    };
    for _ in 0..2 {
        assert_eq!(sweep(dir.path(), &mut read_only), 0);
        assert!(whole(&folder) && orphan.is_file());
    }
    assert_eq!(asked, 4, "once per sweep for the preview and the orphan");
}

/// #3246: a crashed preview whose lock the NFS client refuses (not held,
/// just not lockable) is swept by its age, with its lock file, and so is
/// an orphan lock file.
#[cfg(unix)]
#[test]
fn a_crashed_preview_whose_lock_nfs_refuses_is_swept_with_its_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    let folder = crashed_preview(dir.path(), "Passives");
    let orphan = orphan_lock(dir.path());
    assert_eq!(sweep(dir.path(), &mut nfs_refused), 1);
    assert!(!folder.exists() && !lock_path_for(&folder).exists());
    assert!(!orphan.exists());
}

/// A sweep looks only at the entries directly inside its roots: a crashed
/// preview beside the root, elsewhere or deeper inside it stays, and so
/// does what a staging-named link inside the root points at.
#[test]
fn a_sweep_touches_nothing_outside_its_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("libs");
    let elsewhere = dir.path().join("elsewhere");
    let nested_parent = root.join("Nested");
    std::fs::create_dir_all(&nested_parent).unwrap();
    std::fs::create_dir(&elsewhere).unwrap();
    let beside = crashed_preview(dir.path(), "Beside");
    let away = crashed_preview(&elsewhere, "Away");
    let nested = crashed_preview(&nested_parent, "Deep");
    let inside = crashed_preview(&root, "Passives");
    #[cfg(unix)]
    let link = {
        let link = root.join(format!(".Link{STAGING_MARK}0003"));
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
        link
    };
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut unheld = |staging: &Path| {
        asked.push(staging.to_path_buf());
        owner_of(staging)
    };
    assert_eq!(sweep(&root, &mut unheld), 1);
    assert!(!inside.exists(), "the root's own leftover goes");
    for kept in [&beside, &away, &nested] {
        assert!(whole(kept), "{}", kept.display());
    }
    #[cfg(unix)]
    assert!(link.exists() && away.is_dir(), "a link is not followed");
    let in_root = |path: &PathBuf| path.parent() == Some(root.as_path());
    assert!(asked.iter().all(in_root), "{asked:?}");
}
