//! The native ports of the desktop and the CLI: the one configurator file
//! that names an adapter crate (`scripts/io-census/adapter-users.txt`).
//! Every port that works in projects shares one set of held roots, so a
//! document or an output is written only under a root the root store bound.
//! The window keeps the person's own records in their data folder; a
//! headless run keeps its records in memory (ADR-0006 N11).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_io::{BindEpoch, Failure, ProjectLease, StoreKey};
use signex_io_memory::MemoryPersonalStore;
use signex_io_native::{
    Bin, DistributorHost, Keychain, LibraryOpener, NativeArtifactSink, NativeDistributors,
    NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeLibraryStore,
    NativePersonalStore, NativePickedFiles, NativeProjectLease, NativeRoots, NativeVault,
    NativeVersionHistory, NativeVersionRecorder, OpenedLibrary, OsBin, OsKeychain, ScopedFs,
};
use signex_library::distributors::digikey::{DIGIKEY_AUTH_URL, DIGIKEY_TOKEN_URL};
use signex_library::distributors::keyring::KeyringError;
use signex_library::ports::{CredentialName, MountAccess, Secret};
use signex_library::{
    ClientResult, DistributorAdapter, DistributorSource, LibraryError, LocalGitAdapter,
    MouserAdapter,
};

use super::PortSet;
use crate::config_root::{
    KEYRING_UNUSED_UNDER_OVERRIDE, data_root, is_override_active, user_data_root,
};
#[cfg(any(test, feature = "__internal_tests"))]
use crate::io_ports::BinRefusal;
use crate::io_ports::{Opener, RecycleBin};
use crate::library::http_transport::ReqwestTransport;
use crate::library::settings::digikey_oauth;
use crate::library::{database_mounts, pricing, read_open};

/// The native document store, artifact sink, journal sink, journal reader,
/// version history, version recorder and root store over one set of held
/// roots, the reader of picked files, which holds none, and the store of
/// the person's own records, which holds their data folder alone.
pub fn native_ports() -> PortSet {
    native_ports_binning_into(RecycleBin::default())
}

/// [`native_ports`] without the version recorder: a headless run opens,
/// creates and commits to no repository. Where a repository is (a `gitdir:`
/// file, a link, config includes) is the project folder's say, not the
/// caller's. Its personal records live in memory and end with the run; the
/// one it starts with is put in by [`crate::app::Signex::seed_result_record`].
pub fn headless_ports() -> PortSet {
    let held = Arc::new(ScopedFs::default());
    ports_over(held, RecycleBin::default(), Opener::Refuse)
        .with_personal_store(Box::new(MemoryPersonalStore::new()))
}

/// The store of the person's own records in their real data folder, for the
/// one read a headless run makes of it at its start (ADR-0006 N11). Not in
/// the run's own [`PortSet`], so nothing later in the run reaches it.
pub(crate) fn person_records_port() -> PortSet {
    headless_ports().with_personal_store(Box::new(NativePersonalStore::new(user_data_root())))
}

/// [`native_ports`] whose deletes go to `bin`.
pub(crate) fn native_ports_binning_into(bin: RecycleBin) -> PortSet {
    let held = Arc::new(ScopedFs::default());
    ports_over(Arc::clone(&held), bin, Opener::Native)
        .with_personal_store(Box::new(NativePersonalStore::new(data_root())))
        .with_version_recorder(Box::new(NativeVersionRecorder::new(held)))
}

/// The folder of the project `named` on a command line, resolved by the
/// native adapter before it is bound: the folder itself, or the folder a
/// project file is named in; a path that does not exist is an error.
///
/// # Errors
///
/// The path, or the folder it is named in, does not resolve.
pub(crate) fn named_project_folder(named: &std::path::Path) -> Result<std::path::PathBuf, String> {
    signex_io_native::named_project_folder(named)
}

/// The lease the user's windows and `signex-cli` runs hold projects by, in
/// the user's runtime folder (`docs/AGENT_SOCKET.md`, "Files"). Not in the
/// [`PortSet`]: a shell holds a project before its core starts (ADR-0006,
/// the port table's `ProjectLease` row).
///
/// # Errors
///
/// The user has no runtime folder.
pub fn native_project_lease() -> Result<Arc<dyn ProjectLease>, String> {
    Ok(Arc::new(NativeProjectLease::of_user()?))
}

/// [`native_project_lease`] in `folder` instead, with `others` as the user's
/// other runtime folders: a test's own, so nothing of the user is looked at.
pub fn native_project_lease_in(folder: PathBuf, others: Vec<PathBuf>) -> Arc<dyn ProjectLease> {
    Arc::new(NativeProjectLease::in_folder(folder, others))
}

/// The key those leases know the project file at `path` by.
///
/// # Errors
///
/// No key can name the path.
pub fn project_key(path: &std::path::Path) -> Result<StoreKey, String> {
    StoreKey::root(path.as_os_str().as_encoded_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The document store's bin (#2652): the platform's, or a test's stand-in.
impl Bin for RecycleBin {
    fn move_to_bin(&self, path: &std::path::Path) -> Result<(), Failure> {
        match self {
            Self::Native => OsBin.move_to_bin(path),
            #[cfg(any(test, feature = "__internal_tests"))]
            Self::Fake(fake) => fake.move_to_bin(path).map_err(|refusal| match refusal {
                BinRefusal::NoBin => Failure::NoBin,
                BinRefusal::Failed(reason) => Failure::Io(reason),
            }),
        }
    }
}

/// [`headless_ports`] holding the one folder `root`, bound here before the
/// core starts (ADR-0006 N12: confine roots are configurator input), and
/// the epoch of that bind. For a standalone read of a journal in it; no
/// later bind is made through these ports by that read.
///
/// # Errors
///
/// The store's failure when the folder cannot be held.
pub(crate) fn native_ports_holding(root: StoreKey) -> Result<(PortSet, BindEpoch), Failure> {
    let held = Arc::new(ScopedFs::default());
    let epoch = held.bind(root).map_err(|refused| refused.failure)?;
    let ports = ports_over(held, RecycleBin::default(), Opener::Refuse)
        .with_personal_store(Box::new(MemoryPersonalStore::new()));
    Ok((ports, epoch))
}

/// How this app opens a library: a library server's only when the person
/// confirmed its origin, with the token from the keychain.
struct AppLibraries;

impl LibraryOpener for AppLibraries {
    fn open(&self, path: &Path, access: MountAccess) -> Result<OpenedLibrary, LibraryError> {
        if access == MountAccess::ReadOnlyWithoutHistory {
            let local = read_open::open_local_to_read(path)?;
            return Ok(OpenedLibrary::Local(Box::new(local)));
        }
        if let Some(manifest) = database_mounts::database_manifest_at(path) {
            return database_mounts::with_production_env(|env| {
                database_mounts::open_database(path, manifest, env)
            })
            .map(OpenedLibrary::Server);
        }
        let local = LocalGitAdapter::open(path)?;
        Ok(OpenedLibrary::Local(Box::new(local)))
    }
}

/// The app's distributor clients and its browser.
struct AppDistributors {
    browser: Opener,
}

impl DistributorHost for AppDistributors {
    fn open(&self, path: &Path) -> Result<LocalGitAdapter, LibraryError> {
        read_open::open_local(path)
    }

    fn client(&self, listing: &str, enabled: &[DistributorSource]) -> ClientResult {
        pricing::resolve_client(listing, enabled)
    }

    fn test_key(&self, source: DistributorSource, key: &Secret) -> Result<(), String> {
        /// A part every Mouser key can look up.
        const KNOWN_MPN: &str = "RC0805FR-0710KL";
        if source != DistributorSource::Mouser {
            return Err(format!("{} takes no API key", source.listing_name()));
        }
        let mouser = MouserAdapter::with_api_key(
            "https://api.mouser.com/api/v1/search/keyword",
            key.expose(),
            None,
            ReqwestTransport::shared(),
        );
        let found = mouser.lookup_by_mpn(KNOWN_MPN);
        found.map(|_| ()).map_err(|error| error.to_string())
    }

    fn sign_in(
        &self,
        source: DistributorSource,
        cancel: Arc<AtomicBool>,
    ) -> Result<Option<String>, String> {
        if source != DistributorSource::DigiKey {
            return Err(format!("{} has no sign-in", source.listing_name()));
        }
        let (client_id, client_secret) = digikey_oauth::client_credentials();
        let outcome = digikey_oauth::run_blocking(
            client_id,
            client_secret,
            DIGIKEY_AUTH_URL.to_owned(),
            DIGIKEY_TOKEN_URL.to_owned(),
            digikey_oauth::CancelHandle::from_flag(cancel),
            Some(self.browser),
        );
        match outcome {
            digikey_oauth::Outcome::Connected { account_label } => Ok(Some(account_label)),
            digikey_oauth::Outcome::Cancelled => Ok(None),
            digikey_oauth::Outcome::Failed { reason } => Err(reason),
        }
    }
}

/// The person's keychain. A run under its own config root leaves the
/// distributor entries alone; a library token is the CLI's to keep there.
struct AppKeychain;

fn is_left_alone(name: &CredentialName) -> bool {
    let of_a_library = matches!(name, CredentialName::LibraryToken { .. });
    !of_a_library && is_override_active()
}

impl Keychain for AppKeychain {
    fn keep(&self, name: &CredentialName, secret: &str) -> Result<(), String> {
        if is_left_alone(name) {
            let refused = KeyringError::Backend(KEYRING_UNUSED_UNDER_OVERRIDE.to_owned());
            return Err(refused.to_string());
        }
        OsKeychain.keep(name, secret)
    }

    fn forget(&self, name: &CredentialName) -> Result<(), String> {
        if is_left_alone(name) {
            return Err(KEYRING_UNUSED_UNDER_OVERRIDE.to_owned());
        }
        OsKeychain.forget(name)
    }
}

/// The ports that work in projects, over one set of held roots, and the
/// library slice's, whose sign-in opens `browser`. The caller adds the store
/// of the person's own records.
fn ports_over(held: Arc<ScopedFs>, bin: RecycleBin, browser: Opener) -> PortSet {
    PortSet::default()
        .with_document_store(Box::new(
            NativeDocumentStore::new(Arc::clone(&held)).with_bin(Arc::new(bin)),
        ))
        .with_artifact_sink(Box::new(NativeArtifactSink::new(Arc::clone(&held))))
        .with_picked_files(Box::new(NativePickedFiles))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_version_history(Box::new(NativeVersionHistory::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
        .with_library_store(Box::new(NativeLibraryStore::new(Box::new(AppLibraries))))
        .with_distributors(Box::new(NativeDistributors::new(Box::new(
            AppDistributors { browser },
        ))))
        .with_credential_vault(Box::new(NativeVault::new(Box::new(AppKeychain))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A distributor without that kind of account is refused by name, and
    /// nothing is sent or opened.
    #[test]
    fn a_distributor_without_that_account_is_refused_by_name() {
        let host = AppDistributors {
            browser: Opener::Refuse,
        };
        let key = Secret::new("k".into());

        let tested = host.test_key(DistributorSource::Lcsc, &key);
        let signed_in = host.sign_in(DistributorSource::Mouser, Arc::default());

        assert_eq!(tested, Err("LCSC takes no API key".to_owned()));
        assert_eq!(signed_in, Err("Mouser has no sign-in".to_owned()));
    }
}
