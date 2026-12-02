//! Opening a Database-mode `.snxlib` with a host keychain.

use super::{DatabaseAdapter, KeychainReader, synthesize_legacy_manifest};
use crate::adapter::LibraryError;
use crate::library_file::SnxlibManifest;

impl DatabaseAdapter {
    /// [`Self::from_snxlib`], and a `@signex-keychain:NAME` auth is read
    /// through `keychain` under the account
    /// [`keychain_account`](super::keychain_account) builds from the server's
    /// origin and `NAME` (see [`Self::new_with_keychain`]). A missing entry
    /// refuses and names the entry, never a token. No request is sent.
    ///
    /// The URL comes from the file and an `${env:SIGNEX_NAME}` token is not
    /// bound to a server, so this makes no trust decision: go through
    /// `adapters::open::open_for_read`, or ask the user to trust the server
    /// origin before sending anything with this adapter.
    pub fn from_snxlib_with_keychain(
        manifest: SnxlibManifest,
        keychain: KeychainReader<'_>,
    ) -> Result<Self, LibraryError> {
        Self::new_with_keychain(synthesize_legacy_manifest(manifest), keychain)
    }
}
