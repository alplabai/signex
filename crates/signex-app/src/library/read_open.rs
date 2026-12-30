//! Open a library by its `.snxlib` path to read it, the one place a by-path
//! reader decides between a local library and a library-server one.
//!
//! A local-git file opens fresh from disk, as before. A Database file is
//! never read as a local copy: it reads as the library the app has open from
//! it (trusted when it was opened), and with none open it is refused with
//! why. No by-path reader reaches a library server on its own, so no origin
//! is trusted here that the app did not already trust.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::adapters::open::{LibraryKind, peek_library_mode};
use signex_library::{LibraryAdapter, LibraryError, Symbol};
use uuid::Uuid;

use super::access::LibraryAccess;

/// The open libraries a worker may read a Database library through, each
/// with the `.snxlib` path it was opened from.
pub(crate) type OpenServers = Vec<(PathBuf, LibraryAccess)>;

/// What a by-path reader reads symbols off.
pub(crate) enum SymbolReader<'a> {
    Server(&'a LibraryAccess),
    File(Arc<dyn LibraryAdapter>),
}

impl SymbolReader<'_> {
    pub(crate) fn get_symbol(&self, uuid: Uuid) -> Result<Symbol, LibraryError> {
        match self {
            Self::Server(library) => library.get_symbol(uuid),
            Self::File(library) => library.get_symbol(uuid),
        }
    }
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
/// (`LocalGitAdapter::open_to_read`, exactly as before); a Database file is
/// refused with why. Blocking file read: call it off the UI thread.
pub(crate) fn open_reader(path: &Path) -> Result<Arc<dyn LibraryAdapter>, LibraryError> {
    if is_database(path) {
        return Err(not_mounted(path));
    }
    Ok(Arc::new(LocalGitAdapter::open_to_read(path)?))
}

/// [`open_reader`], but a Database file reads through its entry in
/// `servers` when it has one.
pub(crate) fn symbol_reader<'a>(
    path: &Path,
    servers: &'a OpenServers,
) -> Result<SymbolReader<'a>, LibraryError> {
    if is_database(path) {
        return (servers.iter().find(|(root, _)| root == path))
            .map(|(_, library)| SymbolReader::Server(library))
            .ok_or_else(|| not_mounted(path));
    }
    open_reader(path).map(SymbolReader::File)
}

fn is_database(path: &Path) -> bool {
    matches!(peek_library_mode(path), Ok(LibraryKind::Database))
}

fn not_mounted(path: &Path) -> LibraryError {
    database_refusal(
        path,
        "is not mounted, so it cannot be read here; open it from the Library Browser first",
    )
}

#[cfg(test)]
mod tests;
