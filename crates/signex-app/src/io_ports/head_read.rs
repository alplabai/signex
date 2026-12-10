//! The head of a file nobody vouches for, as a shell port (#3750): opened
//! without blocking, its kind and time taken from the opened handle, never
//! more than the cap read.
//!
//! A pass-through for now, like the capped-read port: it puts the open in the
//! shell's port module, not yet behind a value a test can replace.

use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

use crate::app::untrusted_file::open_nonblocking;

/// Blocking: at most `max_bytes` from the start of the regular file at
/// `path`, and the file's modification time. The time is taken from the
/// handle before the read, so a write during the read leaves a time older
/// than the bytes. A pipe, a device or a folder is an `InvalidInput` error.
pub(crate) fn read_head(
    path: &Path,
    max_bytes: u64,
) -> std::io::Result<(Vec<u8>, Option<SystemTime>)> {
    let file = open_nonblocking(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let modified = meta.modified().ok();
    let mut bytes = Vec::new();
    file.take(max_bytes).read_to_end(&mut bytes)?;
    Ok((bytes, modified))
}

/// Blocking: the modification time of whatever is at `path`, `None` when it
/// cannot be told.
pub(crate) fn modified_time(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}
