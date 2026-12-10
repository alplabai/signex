//! What an open document was last known to hold on disk (#1826).
//!
//! A save compares the file with this fingerprint right before it writes, so a
//! change made by another program (a `git pull`, a sync client, an editor) is
//! never overwritten silently. See `docs/architecture/external-change.md`.

use std::io;
use std::path::{Path, PathBuf};

/// The fingerprint lives in the IO contracts (ADR-0006, IO-1); this path
/// stays for its callers.
pub use signex_io::ContentHash;

/// What one read of a document's file learned: its fingerprint, and the file
/// it really is once symlinks are followed (#1827).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskRead {
    pub hash: ContentHash,
    pub real_path: Option<PathBuf>,
    /// The file's modified time, for `${ModifiedDate}`; `None` when the
    /// file system has none.
    pub modified: Option<std::time::SystemTime>,
}

impl DiskRead {
    /// Taken on the worker that read `text` from `path`.
    pub fn of(path: &Path, text: &str) -> Self {
        Self {
            hash: ContentHash::of(text.as_bytes()),
            real_path: std::fs::canonicalize(path).ok(),
            modified: std::fs::metadata(path).and_then(|m| m.modified()).ok(),
        }
    }

    /// For tests that build a read without a file.
    #[cfg(test)]
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self {
            hash: ContentHash::of(bytes),
            real_path: None,
            modified: None,
        }
    }
}

/// How the file on disk differs from what the document was loaded from or
/// last saved as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskDrift {
    /// The file holds other bytes.
    Changed,
    /// The file is gone.
    Missing,
    /// The folder that held the file is gone too (moved or deleted). A save
    /// cannot re-create it (#1828), so the card offers no Re-create (#1864).
    FolderMissing,
}

impl DiskDrift {
    /// The one wording of the difference, for Messages, errors and the card:
    /// "<file> {describe}".
    pub fn describe(self) -> &'static str {
        match self {
            Self::Changed => "changed on disk since it was opened or last saved",
            Self::Missing => "is missing on disk (deleted or moved)",
            Self::FolderMissing => "cannot be saved: its folder is gone (moved or deleted)",
        }
    }
}

impl DiskDrift {
    /// What became of the save, for Messages.
    pub fn outcome(self) -> &'static str {
        match self {
            Self::FolderMissing => "nothing written, still modified",
            _ => "not saved, still modified",
        }
    }

    /// What the user can do next, for an error that has no card.
    pub fn next_step(self) -> &'static str {
        match self {
            Self::FolderMissing => "Put the folder back, then save again",
            _ => "Save it from its tab to choose Overwrite or Reload",
        }
    }
}

/// How a file is compared with the fingerprints it was known to hold
/// (#3749). Production is [`DiskFile`]; a test may answer for a file the
/// host cannot make.
trait DriftProbe {
    /// Whether `path` still holds one of the `known` fingerprints: a file
    /// with other bytes is `Changed`, a missing one `Missing`, or
    /// `FolderMissing` when its folder is gone too.
    fn drift_from(&self, path: &Path, known: &[ContentHash]) -> io::Result<Option<DiskDrift>>;
}

/// The file on disk.
struct DiskFile;

impl DriftProbe for DiskFile {
    fn drift_from(&self, path: &Path, known: &[ContentHash]) -> io::Result<Option<DiskDrift>> {
        match std::fs::read(path) {
            Ok(bytes) => {
                Ok((!known.contains(&ContentHash::of(&bytes))).then_some(DiskDrift::Changed))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Some(
                if path
                    .parent()
                    .is_some_and(|dir| !dir.as_os_str().is_empty() && !dir.is_dir())
                {
                    DiskDrift::FolderMissing
                } else {
                    DiskDrift::Missing
                },
            )),
            Err(e) => Err(e),
        }
    }
}

/// Whether `path` still holds one of the `known` fingerprints. A blocking
/// read: call it from a worker, never from `update`.
pub fn drift_from(path: &Path, known: &[ContentHash]) -> io::Result<Option<DiskDrift>> {
    let file: &dyn DriftProbe = &DiskFile;
    file.drift_from(path, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_bytes_are_no_drift_and_other_bytes_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.snxsch");
        std::fs::write(&path, b"one").unwrap();
        let one = ContentHash::of(b"one");
        assert_eq!(drift_from(&path, &[one]).unwrap(), None);
        std::fs::write(&path, b"two").unwrap();
        assert_eq!(drift_from(&path, &[one]).unwrap(), Some(DiskDrift::Changed));
        assert_eq!(
            drift_from(&path, &[one, ContentHash::of(b"two")]).unwrap(),
            None
        );
    }

    #[test]
    fn a_vanished_folder_is_not_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let known = [ContentHash::of(b"x")];
        assert_eq!(
            drift_from(&dir.path().join("gone").join("a.snxsch"), &known).unwrap(),
            Some(DiskDrift::FolderMissing)
        );
    }

    #[test]
    fn a_vanished_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let known = [ContentHash::of(b"x")];
        assert_eq!(
            drift_from(&dir.path().join("gone"), &known).unwrap(),
            Some(DiskDrift::Missing)
        );
    }
}
