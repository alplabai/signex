//! The write locks of the libraries a branch switch changes (#3826).

use std::path::{Path, PathBuf};

use crate::adapter::LibraryError;
use crate::adapters::local_git::{
    HeldWriteLock, enclosing_library_file, hold_library_write_lock, write_lock_path,
};

/// Finds the library a file belongs to and takes that library's write lock.
pub(crate) trait LibraryLocks {
    /// Holds a lock until it is dropped.
    type Held;
    /// The `.snxlib` of the nearest folder at or above `path`'s folder.
    fn library_of(&self, path: &Path) -> Option<PathBuf>;
    /// The lock file of `library`; two libraries that share one share a lock.
    fn lock_path(&self, library: &Path) -> PathBuf;
    /// Take the write lock of `library`, refused after the usual wait.
    fn hold(&self, library: &Path) -> Result<Self::Held, LibraryError>;
}

/// The locks on disk, the same ones a library save takes.
pub(crate) struct LocalLibraryLocks;

impl LibraryLocks for LocalLibraryLocks {
    type Held = HeldWriteLock;

    fn library_of(&self, path: &Path) -> Option<PathBuf> {
        enclosing_library_file(path)
    }

    fn lock_path(&self, library: &Path) -> PathBuf {
        write_lock_path(library)
    }

    fn hold(&self, library: &Path) -> Result<HeldWriteLock, LibraryError> {
        hold_library_write_lock(library)
    }
}
