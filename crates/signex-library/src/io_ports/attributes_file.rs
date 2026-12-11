//! The `.gitattributes` of a library, which is never followed as a link
//! (#3750).
//!
//! A cloned library can ship `.gitattributes` as a link to any file, its own
//! `.git/config` included. The rules are written only to a regular file.

use std::io;
use std::path::Path;

/// What is at the path of the attributes file, a link not followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// Nothing is there.
    Absent,
    /// A regular file.
    Regular,
    /// A link, wherever it ends, or something else that is not a regular
    /// file.
    Other,
}

/// Access to the library's `.gitattributes`.
pub(crate) trait AttributesFile {
    /// What is at `path` now, a link not followed.
    fn place(&self, path: &Path) -> io::Result<Place>;

    /// Blocking: the text of the file at `path`.
    fn read_to_string(&self, path: &Path) -> io::Result<String>;

    /// Blocking: replace the file at `path` with `bytes`, only if it is
    /// still [`Place::Regular`]. False when it is not: nothing was written.
    fn write_regular(&self, path: &Path, bytes: &[u8]) -> io::Result<bool>;
}

/// The attributes file on the local disk.
pub(crate) struct LocalAttributesFile;

impl AttributesFile for LocalAttributesFile {
    fn place(&self, path: &Path) -> io::Result<Place> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_file() => Ok(Place::Regular),
            Ok(_) => Ok(Place::Other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Place::Absent),
            Err(error) => Err(error),
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write_regular(&self, path: &Path, bytes: &[u8]) -> io::Result<bool> {
        if self.place(path)? != Place::Regular {
            return Ok(false);
        }
        // Replaces what is at `path` and never follows a link, so a link
        // swapped in since the look above cannot move the write elsewhere.
        signex_types::atomic_io::atomic_write(path, bytes)?;
        Ok(true)
    }
}
