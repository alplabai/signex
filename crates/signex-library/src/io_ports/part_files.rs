//! The folders and files a new part's write makes and, on failure, takes
//! back (#4126).

use std::fs;
use std::io;
use std::path::Path;

use crate::adapter::LibraryError;

/// The file access of a new part's write, apart from the file write itself
/// ([`super::NewFile`]).
pub(crate) trait PartFiles {
    /// Whether a folder is at `path`, a link to one included.
    fn holds_folder(&self, path: &Path) -> bool;
    /// Make the folder `dir` when nothing is there; whether it was made.
    fn make_missing_folder(&self, dir: &Path) -> io::Result<bool>;
    /// Refuse a `path` that resolves outside the library folder `root`.
    fn confine(&self, root: &Path, path: &Path) -> Result<(), LibraryError>;
    /// [`Self::confine`] for a write that makes the folders it lacks: the
    /// nearest part of `path` that is there (a link included) must resolve
    /// inside `root`, so a link anywhere up the chain cannot lead the
    /// folders it makes out of the library.
    fn confine_chain(&self, root: &Path, path: &Path) -> Result<(), LibraryError>;
    /// Remove the folder or file at `path`; a folder only when it is empty.
    fn take_back(&self, path: &Path) -> io::Result<()>;
}

/// The part's folders and files on the local disk.
pub(crate) struct LocalPartFiles;

impl PartFiles for LocalPartFiles {
    fn holds_folder(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn make_missing_folder(&self, dir: &Path) -> io::Result<bool> {
        if dir.try_exists()? {
            return Ok(false);
        }
        fs::create_dir(dir)?;
        Ok(true)
    }

    fn confine(&self, root: &Path, path: &Path) -> Result<(), LibraryError> {
        crate::adapter::ensure_inside_library(root, path)
    }

    fn confine_chain(&self, root: &Path, path: &Path) -> Result<(), LibraryError> {
        let nearest = (path.ancestors())
            .find(|part| fs::symlink_metadata(part).is_ok())
            .unwrap_or(root);
        crate::adapter::ensure_inside_library(root, nearest)
    }

    fn take_back(&self, path: &Path) -> io::Result<()> {
        if path.is_dir() {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    }
}
