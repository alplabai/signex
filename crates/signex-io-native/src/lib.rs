//! `signex-io-native`: the native adapters of ADR-0006 ("Crates of the IO
//! path"), the `signex-io` ports on the desktop and CLI file system. Only a
//! configurator listed in `scripts/io-census/adapter-users.txt` may name it.
//!
//! - [`ScopedFs`]: the confine roots, opened and bound when they are granted
//!   (B7), shared by the native ports.
//! - [`NativeRoots`]: the `StoreRoots` port, which binds and releases them.
//! - [`NativeDocumentStore`]: the `DocumentStore` port under them.
//! - [`NativeArtifactSink`]: the `ArtifactSink` port under them.
//! - [`NativeJournalSink`]: the `JournalSink` port under them.
//! - [`NativePersonalStore`]: the `PersonalStore` port, in the person's data
//!   folder.
//! - [`NativePickedFiles`]: the `PickedFileReader` port, which holds no root.
//! - [`NativeProjectLease`]: the `ProjectLease` port, in the user's runtime
//!   folder.
//! - [`NativeRecoveryStore`]: the `RecoveryStore` port, in the recovery
//!   folder under the person's configuration.
//! - [`NativeVersionHistory`]: the `VersionHistory` port of `signex-vcs`
//!   under them.
//! - [`NativeVersionRecorder`]: the `VersionRecorder` port of `signex-vcs`
//!   under them.
//! - [`NativeLibraryStore`], [`NativeDistributors`], [`NativeVault`]: the
//!   `LibraryStore`, `DistributorService` and `CredentialVault` ports of
//!   `signex-library`. [`DistributorClients`] is the distributors' real host,
//!   over [`ReqwestTransport`].
//! - [`NativeConverter`]: the `ForeignConverter` port of `signex-library`.

mod artifact_sink;
mod bin;
mod converter;
mod credential_vault;
mod digikey_client;
mod digikey_sign_in;
mod distributor_clients;
mod distributors;
mod document_store;
mod file_by_path;
mod folder_by_path;
mod granted_listing;
mod history_view;
mod http_transport;
mod journal_leftover;
mod journal_reader;
mod journal_sink;
mod library_store;
mod named_folder;
mod old_outputs;
mod package;
mod path_operation;
mod personal_store;
mod picked_file_reader;
mod picked_folder;
mod project_lease;
mod recovery_store;
mod repository_change;
mod roots;
mod scoped_fs;
mod version_history;
mod version_recorder;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_artifacts;
#[cfg(test)]
mod tests_file_by_path;
#[cfg(test)]
mod tests_folder_by_path;
#[cfg(test)]
mod tests_granted_listing;
#[cfg(test)]
mod tests_history_view;
#[cfg(test)]
mod tests_holders;
#[cfg(test)]
mod tests_journal;
#[cfg(test)]
mod tests_journal_leftover;
#[cfg(test)]
mod tests_journal_reader;
#[cfg(test)]
mod tests_library_slice;
#[cfg(test)]
mod tests_package;
#[cfg(test)]
mod tests_path_operation;
#[cfg(test)]
mod tests_personal_store;
#[cfg(test)]
mod tests_picked_read;
#[cfg(test)]
mod tests_ports;
#[cfg(test)]
mod tests_recovery_moves;
#[cfg(test)]
mod tests_recovery_store;
#[cfg(test)]
mod tests_repository_change;
#[cfg(test)]
mod tests_version_history;
#[cfg(test)]
mod tests_version_recorder;

pub use artifact_sink::{CaseProbe, NativeArtifactSink};
pub use bin::{Bin, OsBin};
pub use converter::NativeConverter;
pub use credential_vault::{Keychain, NativeVault, OsKeychain};
pub use digikey_client::digikey_client_configured;
pub use distributor_clients::DistributorClients;
pub use distributors::{DistributorHost, NativeDistributors};
pub use document_store::{NativeDocumentStore, token_of};
pub use http_transport::ReqwestTransport;
pub use journal_reader::NativeJournalReader;
pub use journal_sink::NativeJournalSink;
pub use library_store::{
    LibraryOpener, NativeLibraryStore, OpenedLibrary, open_library, open_server,
};
pub use named_folder::named_project_folder;
pub use personal_store::NativePersonalStore;
pub use picked_file_reader::NativePickedFiles;
pub use project_lease::NativeProjectLease;
pub use recovery_store::NativeRecoveryStore;
pub use roots::NativeRoots;
pub use scoped_fs::{RootRefused, Scoped, ScopedFs};
pub use version_history::NativeVersionHistory;
pub use version_recorder::NativeVersionRecorder;
