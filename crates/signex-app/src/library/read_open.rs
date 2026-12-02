//! Open a library by its `.snxlib` path to read it, the one place a by-path
//! reader decides between a local library and a library-server one.
//!
//! A local-git file opens fresh from disk, as before. A Database file is
//! never read as a local copy: it reads through the adapter the app has
//! mounted for it (trusted when it was mounted), and with none mounted it is
//! refused with why. No by-path reader reaches a library server on its own,
//! so no origin is trusted here that the app did not already trust.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::adapters::open::{LibraryKind, peek_library_mode};
use signex_library::{LibraryAdapter, LibraryError, LibrarySet};
use uuid::Uuid;

use signex_library::adapters::local_git::LocalGitAdapter;

/// The mounted adapters a worker may read a Database library through, each
/// with the `.snxlib` path it was mounted from.
pub(crate) type MountedReaders = Vec<(PathBuf, Arc<dyn LibraryAdapter>)>;

/// The mounted adapter of each of `libraries` (id and `.snxlib` path), for a
/// worker. Cheap: clones handles only, so it is fine on the UI thread.
pub(crate) fn mounted_readers(
    set: &LibrarySet,
    libraries: impl IntoIterator<Item = (Uuid, PathBuf)>,
) -> MountedReaders {
    libraries
        .into_iter()
        .filter_map(|(id, path)| Some((path, set.get_shared(id)?)))
        .collect()
}

/// Why the library server library at `path` is not read.
fn database_refusal(path: &Path, reason: &str) -> LibraryError {
    LibraryError::InvalidData(format!(
        "{} lives on a library server (mode = database) and {reason}",
        path.display()
    ))
}

/// Refuse the library at `path` when it lives on a library server, for a
/// reader or writer that needs the library's files or Git. A file that does
/// not parse is not refused here: the opener that follows reports why.
/// Blocking file read: call it off the UI thread.
pub(crate) fn refuse_database(path: &Path) -> Result<(), LibraryError> {
    match peek_library_mode(path) {
        Ok(LibraryKind::Database) => Err(database_refusal(
            path,
            "cannot be used here, which needs the library's local files",
        )),
        _ => Ok(()),
    }
}

/// Open the library at `path` to read it as a local library, for a reader
/// that needs its files or its `LocalGitAdapter` API: a library-server
/// library is refused with why. Blocking file read.
pub(crate) fn open_local_to_read(path: &Path) -> Result<LocalGitAdapter, LibraryError> {
    refuse_database(path)?;
    LocalGitAdapter::open_to_read(path)
}

/// `LocalGitAdapter::open` for a writer that commits to the library's Git
/// history: a library-server library is refused with a reason a retry cannot
/// clear (`retry_cannot_fix`), instead of being written as a local copy.
/// Blocking file read.
pub(crate) fn open_local(path: &Path) -> Result<LocalGitAdapter, LibraryError> {
    refuse_database(path)?;
    LocalGitAdapter::open(path)
}

/// Open the library at `path` to read it. This is the single call site for
/// by-path reads: a local-git file opens without its Git history
/// (`LocalGitAdapter::open_to_read`, exactly as before); a Database file reads
/// through its entry in `mounted`, and is refused with why when it is not
/// mounted. Blocking file read: call it off the UI thread.
pub(crate) fn open_reader(
    path: &Path,
    mounted: &[(PathBuf, Arc<dyn LibraryAdapter>)],
) -> Result<Arc<dyn LibraryAdapter>, LibraryError> {
    if let Ok(LibraryKind::Database) = peek_library_mode(path) {
        return mounted
            .iter()
            .find(|(root, _)| root == path)
            .map(|(_, adapter)| Arc::clone(adapter))
            .ok_or_else(|| {
                database_refusal(
                    path,
                    "is not mounted, so it cannot be read here; open it from the Library Browser first",
                )
            });
    }
    Ok(Arc::new(LocalGitAdapter::open_to_read(path)?))
}

#[cfg(test)]
mod tests;
