//! Why a file-system operation of this crate failed.

use std::io;
use std::path::PathBuf;

/// A failed file-system operation, with the path it was about.
#[derive(Debug, thiserror::Error)]
pub enum FsError {
    /// Nothing is at the path.
    #[error("{} was not found", .0.display())]
    NotFound(PathBuf),
    /// Something is at the path of an exclusive create (`write_new`,
    /// `create_new_folder`); it was left as it is.
    #[error("{} already exists", .0.display())]
    AlreadyExists(PathBuf),
    /// The path names a folder, a device or a pipe, not a regular file.
    #[error("{} is not a regular file", .0.display())]
    NotAFile(PathBuf),
    /// The file holds more than the caller's cap.
    #[error("{} is larger than {max_bytes} bytes", .path.display())]
    TooLarge { path: PathBuf, max_bytes: u64 },
    /// Any other operating-system refusal. The inner error is kept whole, so a
    /// caller can still tell the atomic write's read-only refusal
    /// (`signex_types::atomic_io::is_read_only_file_refusal`).
    #[error("{}: {source}", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The library at `path` could not be read as a local library: it is not
    /// one, it lives on a library server, or its tables cannot be listed.
    #[error("{}: {reason}", .path.display())]
    Library { path: PathBuf, reason: String },
}

impl FsError {
    /// `source` as it happened at `path`: a missing file is `NotFound`.
    pub(crate) fn from_io(path: &std::path::Path, source: io::Error) -> Self {
        if source.kind() == io::ErrorKind::NotFound {
            Self::NotFound(path.to_path_buf())
        } else {
            Self::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    }

    /// `source` as an exclusive create at `path` gave it: a taken name is
    /// `AlreadyExists`.
    pub(crate) fn from_exclusive(path: &std::path::Path, source: io::Error) -> Self {
        if source.kind() == io::ErrorKind::AlreadyExists {
            Self::AlreadyExists(path.to_path_buf())
        } else {
            Self::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    }
}
