//! A capped read of a file nobody vouches for, as a shell port (#3620): the
//! one open of [`read_regular_file`], its kind and size decided on the opened
//! handle, never more than the cap read.
//!
//! A caller that takes the read as a value goes through [`RegularFileRead`]
//! (#3750), with [`LocalRegularFiles`] reading the local disk; `read_capped`
//! is the same read as a plain function.

use std::io::Read as _;
use std::path::Path;
use std::time::SystemTime;

use crate::app::untrusted_file::{
    UntrustedRead, open_nonblocking, read_regular_file, refused_open,
};

/// Blocking: the bytes of the regular file at `path`, at most `max_bytes`.
pub(crate) fn read_capped(path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead> {
    read_regular_file(path, max_bytes)
}

/// The first bytes of a file and its modification time, both from one opened
/// handle.
#[derive(Debug)]
pub(crate) struct FileHead {
    pub bytes: Vec<u8>,
    /// Taken before the bytes were read.
    pub modified: Option<SystemTime>,
}

/// The capped regular-file read as a port. The document head read and the
/// checklist library read take it through `dyn`, so neither names a read
/// call of its own (#3750).
pub(crate) trait RegularFileRead {
    /// Blocking: the bytes of the regular file at `path`, at most `max_bytes`.
    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead>;

    /// Blocking: at most the first `max_bytes` of the regular file at `path`;
    /// a longer file is not refused, only its head is read. One open that
    /// never blocks on a FIFO, the kind and the time read from that handle.
    fn read_head(&self, path: &Path, max_bytes: u64) -> Result<FileHead, UntrustedRead>;
}

/// The regular-file read on the local disk.
pub(crate) struct LocalRegularFiles;

impl RegularFileRead for LocalRegularFiles {
    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, UntrustedRead> {
        read_regular_file(path, max_bytes)
    }

    fn read_head(&self, path: &Path, max_bytes: u64) -> Result<FileHead, UntrustedRead> {
        let file = open_nonblocking(path).map_err(|error| refused_open(path, error))?;
        let meta = file.metadata().map_err(UntrustedRead::Io)?;
        if !meta.is_file() {
            return Err(UntrustedRead::NotARegularFile);
        }
        let modified = meta.modified().ok();
        let mut bytes = Vec::new();
        file.take(max_bytes)
            .read_to_end(&mut bytes)
            .map_err(UntrustedRead::Io)?;
        Ok(FileHead { bytes, modified })
    }
}

/// Blocking: whether nothing is at `path`, asked of the port. The open follows
/// links, so a dangling one is nothing. Every other failure means that
/// something is there: a file that cannot be read, or one another program
/// holds.
pub(crate) fn is_nothing_at(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    matches!(
        disk.read_head(path, 0),
        Err(UntrustedRead::Io(error)) if matches!(error.kind(), NotFound | NotADirectory)
    )
}
