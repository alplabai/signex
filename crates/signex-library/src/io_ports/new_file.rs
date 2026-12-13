//! A file the library creates and must never write over (#3750).

use std::io;
use std::path::Path;

/// Creating a file that is not there yet.
pub(crate) trait NewFile {
    /// Blocking: write `bytes` to `path` only if nothing is there, a dangling
    /// link included; [`io::ErrorKind::AlreadyExists`] otherwise, with
    /// nothing at `path` changed. Missing parent folders are made.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
}

/// New files on the local disk.
pub(crate) struct LocalNewFile;

impl NewFile for LocalNewFile {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        signex_types::atomic_io::atomic_write_new(path, bytes)
    }
}
