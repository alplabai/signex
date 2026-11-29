//! The lock a staged preview's owner holds for the preview's lifetime
//! (#3234), so the stale sweep of another running Signex never takes it.
//!
//! The lock file sits beside the staging folder, named after it with
//! [`LOCK_SUFFIX`] (inside, it would move into the library). The owner
//! creates it right after the folder and holds an exclusive lock on it
//! (`flock` on Unix, `LockFileEx` on Windows, through std) until the
//! preview is discarded, moved into place or dropped; the system releases
//! the lock when the process ends, a crash included. A sweep that can take
//! the lock knows the owner is gone; one that finds it held, or cannot open
//! the file, leaves the preview ([`owner_of`], #3246).

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// What a staging folder's lock file adds to the folder's name.
pub const LOCK_SUFFIX: &str = ".lock";

/// The lock file of the staging folder `staging`.
pub fn lock_path_for(staging: &Path) -> PathBuf {
    let mut name = staging.as_os_str().to_os_string();
    name.push(LOCK_SUFFIX);
    PathBuf::from(name)
}

/// A lock file held open, locked unless a sweep found it unlockable
/// ([`Owner::Untold`]): removed, then closed (which releases any lock),
/// when dropped.
#[derive(Debug)]
pub(super) struct HeldLock {
    path: PathBuf,
    file: File,
}

impl Drop for HeldLock {
    fn drop(&mut self) {
        // Removed while still locked: whoever opens it after finds no file.
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                log::warn!(
                    "library import: the preview lock {} stays: {e}",
                    self.path.display()
                );
            }
            _ => {}
        }
    }
}

/// A staged preview's lock, shared by every clone of the preview. Held
/// until [`Self::release`] or until the last clone drops.
#[derive(Debug, Clone)]
pub struct PreviewLock {
    path: PathBuf,
    held: Arc<Mutex<Option<HeldLock>>>,
}

impl PreviewLock {
    /// Create and lock the lock file of the staging folder `staging`. A
    /// lock file already there is refused (`AlreadyExists`), never reused.
    pub fn take(staging: &Path) -> io::Result<Self> {
        let path = lock_path_for(staging);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        let held = HeldLock {
            path: path.clone(),
            file,
        };
        let locked = held.file.try_lock();
        match locked {
            Ok(()) => Ok(Self {
                path,
                held: Arc::new(Mutex::new(Some(held))),
            }),
            // `held` drops here and removes the file it created.
            Err(TryLockError::WouldBlock) => Err(io::Error::from(ErrorKind::WouldBlock)),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Remove the lock file and let go of the lock, for every clone. Once
    /// the folder is gone the lock guards nothing, and the file must go
    /// before the parent folders the preview made can.
    pub fn release(&self) {
        let held = self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(held);
    }
}

/// Two locks are equal when they lock the same file.
impl PartialEq for PreviewLock {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for PreviewLock {}

/// What a sweep finds of a staging folder's owner.
#[derive(Debug)]
pub(super) enum Owner {
    /// No lock file: a preview from before the lock, or one whose owner
    /// removed it. Its age alone decides.
    Unknown,
    /// The owner is gone; the sweep now holds the lock, and dropping it
    /// removes the lock file.
    Gone(HeldLock),
    /// The lock file opened for writing, but the NFS client refused the
    /// lock as on a read-only descriptor (`EBADF`, #3246). No owner can
    /// hold it there either, so the age alone decides, and dropping it
    /// removes the lock file with the folder.
    Untold(HeldLock),
    /// The lock file is readable but sits on a read-only file system
    /// (#3246): nothing there can be removed, so the sweep leaves the
    /// preview without trying and without calling it in use.
    ReadOnly,
    /// A running process holds the lock, the lock file cannot be opened or
    /// read as one, or the lock failed for any reason but the NFS refusal
    /// (Caner, 2026-11-29): the preview stays.
    Alive,
}

/// The owner of the staging folder `staging`, by its lock file. The file
/// is opened for reading and writing (a Linux NFS client takes the lock
/// through `fcntl`, which refuses a read-only descriptor, #3246), without
/// following a link, and must be a plain file.
pub(super) fn owner_of(staging: &Path) -> Owner {
    let path = lock_path_for(staging);
    let file = match open_lock(&path, true) {
        Err(e) => return owner_after_open_error(&e, || open_lock(&path, false).is_ok()),
        Ok(file) => file,
    };
    let plain = std::fs::symlink_metadata(&path)
        .is_ok_and(|meta| meta.is_file() && !super::empty_dir::is_link(&meta));
    if !plain || !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Owner::Alive;
    }
    let locked = file.try_lock();
    owner_after_try_lock(locked, path, file)
}

/// Open the lock file `path` for reading, and for writing when `write`,
/// never following a link and never waiting on it.
fn open_lock(path: &Path, write: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(write);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options.open(path)
}

/// The owner when the read and write open of its lock file failed with
/// `error`. No file is unknown; a read-only file system whose lock file is
/// still `readable` is [`Owner::ReadOnly`]; any other failure, a file this
/// account cannot open included, keeps the preview as alive.
pub(super) fn owner_after_open_error(error: &io::Error, readable: impl FnOnce() -> bool) -> Owner {
    match error.kind() {
        ErrorKind::NotFound => Owner::Unknown,
        ErrorKind::ReadOnlyFilesystem if readable() => Owner::ReadOnly,
        _ => Owner::Alive,
    }
}

/// The owner once the lock file `path` is open as `file` and the lock was
/// tried. Only the NFS read-only descriptor refusal ([`refused_by_nfs`])
/// is [`Owner::Untold`]; a holder and every other lock error (a lock
/// service that is down included) keep the preview alive (Caner,
/// 2026-11-29). The lock file is removed later only through a returned
/// [`HeldLock`], never on the alive path.
pub(super) fn owner_after_try_lock(
    locked: Result<(), TryLockError>,
    path: PathBuf,
    file: File,
) -> Owner {
    match locked {
        Ok(()) => Owner::Gone(HeldLock { path, file }),
        Err(TryLockError::WouldBlock) => Owner::Alive,
        Err(TryLockError::Error(e)) if refused_by_nfs(&e) => {
            log::info!(
                "library import: the preview lock {} cannot be taken ({e}); its age decides",
                path.display()
            );
            Owner::Untold(HeldLock { path, file })
        }
        Err(TryLockError::Error(e)) => {
            log::info!(
                "library import: the preview lock {} cannot be taken ({e}); the preview stays",
                path.display()
            );
            Owner::Alive
        }
    }
}

/// The error a Linux NFS client gives a lock on a descriptor it takes as
/// read-only (`EBADF`, #3246). No other system gives it for a lock.
fn refused_by_nfs(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(libc::EBADF)
    }
    #[cfg(not(unix))]
    {
        // ast-grep-ignore: no-binding-silencer (the error is read only on Unix)
        let _ = error;
        false
    }
}
