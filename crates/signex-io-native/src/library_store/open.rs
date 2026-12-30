//! Opening a library: its files here, or its library server.

use std::path::Path;
use std::sync::Arc;

use signex_library::adapters::database::{DatabaseAdapter, KeychainReader};
use signex_library::manifest::LibraryMode;
use signex_library::ports::MountAccess;
use signex_library::{LibraryAdapter, LibraryError, LibraryFile, LocalGitAdapter, SnxlibManifest};

use super::OpenedLibrary;

/// Open the library whose `.snxlib` file is at `path`. One that lives on a
/// library server goes to `server`, with its manifest: whether that server is
/// asked, and with whose token, is the host's to say. Opened without its Git
/// history it is read from its files, and one on a server is refused.
///
/// # Errors
///
/// Why it did not open. A server library never opens as a local copy.
pub fn open_library(
    path: &Path,
    access: MountAccess,
    server: impl FnOnce(SnxlibManifest) -> Result<Arc<DatabaseAdapter>, LibraryError>,
) -> Result<OpenedLibrary, LibraryError> {
    if access == MountAccess::ReadOnlyWithoutHistory {
        return Ok(LocalGitAdapter::open_to_read(path)?.into());
    }
    if let Some(manifest) = server_manifest_at(path) {
        return server(manifest).map(OpenedLibrary::Server);
    }
    Ok(LocalGitAdapter::open(path)?.into())
}

/// Open the library server's library `manifest`, read from `path`, with the
/// token `keychain` gives for it. The server must answer. The host decided
/// that it may be asked.
///
/// # Errors
///
/// Why it did not open.
pub fn open_server(
    path: &Path,
    manifest: SnxlibManifest,
    keychain: KeychainReader<'_>,
) -> Result<Arc<DatabaseAdapter>, LibraryError> {
    let adapter = DatabaseAdapter::from_snxlib_with_keychain(manifest, keychain)?;
    adapter.list_tables().map_err(|e| {
        LibraryError::Backend(format!(
            "library server for {} did not answer: {e}",
            path.display()
        ))
    })?;
    Ok(Arc::new(adapter))
}

/// The manifest of the server library at `path`, or `None` for anything else:
/// a local library, a missing file or an unreadable one. The local open
/// reports those itself, and it refuses a server library's file.
fn server_manifest_at(path: &Path) -> Option<SnxlibManifest> {
    let text = std::fs::read_to_string(path).ok()?;
    let file = LibraryFile::parse(&text).ok()?;
    matches!(file.manifest.mode, LibraryMode::Database { .. }).then_some(file.manifest)
}
