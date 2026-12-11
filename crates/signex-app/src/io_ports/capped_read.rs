//! A capped read of a file nobody vouches for, as a shell port (#3620): the
//! one open of [`read_regular_file`], its kind and size decided on the opened
//! handle, never more than the cap read.
//!
//! A pass-through for now, like the clock port's `sleep`: it puts the read
//! in the shell's port module, not yet behind a value a test can replace.

use std::path::Path;

use crate::app::untrusted_file::{UntrustedRead, read_regular_file};

/// Blocking: the bytes of the regular file at `path`, at most `max_bytes`.
pub(crate) fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead> {
    read_regular_file(path, max_bytes)
}

/// The capped regular-file read as a port. The document head read and the
/// checklist library read take it through `dyn`, so neither names a read
/// call of its own (#3750).
pub(crate) trait RegularFileRead {
    /// Blocking: the bytes of the regular file at `path`, at most `max_bytes`.
    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead>;
}

/// The regular-file read on the local disk.
pub(crate) struct LocalRegularFiles;

impl RegularFileRead for LocalRegularFiles {
    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead> {
        read_regular_file(path, max_bytes)
    }
}
