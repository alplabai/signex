//! The `.gitattributes` of a library, judged by where it really is (#3750).
//!
//! A cloned library can ship `.gitattributes` as a link to any file. The rules
//! are written only when the link, resolved now, ends at a regular file under
//! the library's own folder.

use std::io;
use std::path::Path;

/// Where the file at a path really is, set against the library folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Confined {
    /// Nothing is there.
    Absent,
    /// A regular file under the library folder, or a link that ends at one.
    Inside,
    /// A link that leaves the folder or dangles, or something that is not a
    /// regular file.
    Refused,
}

/// Access to the library's `.gitattributes`.
pub(crate) trait AttributesFile {
    /// Where `path` really is, set against `root`.
    fn confine(&self, root: &Path, path: &Path) -> io::Result<Confined>;

    /// Blocking: the text of the file `path` names (a link is followed).
    fn read_to_string(&self, path: &Path) -> io::Result<String>;

    /// Blocking: write `bytes` to the file `path` ends at, only if it is
    /// still [`Confined::Inside`] `root`. False when it is not: nothing was
    /// written. A link is written through and kept.
    fn write_confined(&self, root: &Path, path: &Path, bytes: &[u8]) -> io::Result<bool>;
}

/// The attributes file on the local disk.
pub(crate) struct LocalAttributesFile;

impl AttributesFile for LocalAttributesFile {
    fn confine(&self, root: &Path, path: &Path) -> io::Result<Confined> {
        match std::fs::symlink_metadata(path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Confined::Absent),
            Err(error) => return Err(error),
        }
        let root = std::fs::canonicalize(root)?;
        // A link that dangles or loops cannot be canonicalised: refused.
        let Ok(target) = std::fs::canonicalize(path) else {
            return Ok(Confined::Refused);
        };
        let regular = std::fs::symlink_metadata(&target).is_ok_and(|meta| meta.is_file());
        Ok(if regular && target.starts_with(&root) {
            Confined::Inside
        } else {
            Confined::Refused
        })
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write_confined(&self, root: &Path, path: &Path, bytes: &[u8]) -> io::Result<bool> {
        if self.confine(root, path)? != Confined::Inside {
            return Ok(false);
        }
        // The file the link ends at, so the replace lands on that file and
        // the link stays where it is.
        let target = std::fs::canonicalize(path)?;
        signex_types::atomic_io::atomic_write_existing_dir(&target, bytes)?;
        Ok(true)
    }
}
