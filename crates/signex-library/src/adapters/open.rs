//! Open a `.snxlib` by what its mode says: a local library on disk, or a
//! library on a library server. A server library never opens as a local one.

use std::path::Path;
use std::sync::Arc;

use super::database::{DatabaseAdapter, KeychainReader};
use super::local_git::LocalGitAdapter;
use crate::adapter::{LibraryAdapter, LibraryError};
use crate::library_file::LibraryFile;
use crate::manifest::LibraryMode;

/// Where a library's rows live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryKind {
    /// Files beside the `.snxlib`, optionally under Git.
    LocalGit,
    /// A library server, reached over HTTP.
    Database,
}

fn read_library_file(path: &Path) -> Result<LibraryFile, LibraryError> {
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => LibraryError::LibraryFileMissing {
            path: path.to_path_buf(),
        },
        _ => LibraryError::Io(e),
    })?;
    Ok(LibraryFile::parse_with(
        &text,
        &crate::tables::repair_short_component_row,
    )?)
}

fn kind_of(file: &LibraryFile) -> LibraryKind {
    match file.manifest.mode {
        LibraryMode::LocalGit => LibraryKind::LocalGit,
        LibraryMode::Database { .. } => LibraryKind::Database,
    }
}

/// Which kind of library the `.snxlib` at `path` is, without connecting to
/// anything. Blocking file read: call it off the UI thread.
pub fn peek_library_mode(path: &Path) -> Result<LibraryKind, LibraryError> {
    read_library_file(path).map(|file| kind_of(&file))
}

/// Open the library at `path` to read it, routed by its mode.
///
/// A local-git file opens as a [`LocalGitAdapter`] without looking at its Git
/// history (reads only). A Database file opens as a [`DatabaseAdapter`] with
/// `keychain` resolving a `@signex-keychain:NAME` auth, and the server is asked
/// for its table list once, so an unreachable server, a refused token or a
/// missing keychain entry is an error that says why. There is no fallback from
/// a Database file to a local copy. Blocking file and network IO: call it off
/// the UI thread.
pub fn open_for_read(
    path: &Path,
    keychain: KeychainReader<'_>,
) -> Result<Arc<dyn LibraryAdapter>, LibraryError> {
    let file = read_library_file(path)?;
    match kind_of(&file) {
        LibraryKind::LocalGit => Ok(Arc::new(LocalGitAdapter::open_to_read(path)?)),
        LibraryKind::Database => {
            let adapter = DatabaseAdapter::from_snxlib_with_keychain(file.manifest, keychain)?;
            adapter.list_tables().map_err(|e| {
                LibraryError::Backend(format!(
                    "library server for {} did not answer: {e}",
                    path.display()
                ))
            })?;
            Ok(Arc::new(adapter))
        }
    }
}

#[cfg(test)]
mod tests;
