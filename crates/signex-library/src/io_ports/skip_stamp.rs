//! The version stamp of a file a listing skips (#3757).

use std::path::Path;
use std::time::SystemTime;

/// When a file last changed, so a listing warns about a skipped file once per
/// version of it and not on every refresh.
pub(crate) trait SkipStamp {
    /// The modification time of `path`; the epoch when it cannot be read.
    fn modified(&self, path: &Path) -> SystemTime;
}

/// The stamp read from the file system.
pub(crate) struct LocalSkipStamp;

impl SkipStamp for LocalSkipStamp {
    fn modified(&self, path: &Path) -> SystemTime {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH)
    }
}
