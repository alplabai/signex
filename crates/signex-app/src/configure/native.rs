//! The native ports of the desktop and the CLI: the one configurator file
//! that names an adapter crate (`scripts/io-census/adapter-users.txt`).
//! Every port that works in projects shares one set of held roots, so a
//! document or an output is written only under a root the root store bound.
//! The window keeps the person's own records in their data folder; a
//! headless run keeps its records in memory (ADR-0006 N11).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{BindEpoch, Failure, ProjectLease, RecoveryStore, StoreKey};
use signex_io_memory::{MemoryPersonalStore, MemoryRecoveryStore};
use signex_io_native::{
    Bin, DistributorClients, Keychain, LibraryOpener, NativeArtifactSink, NativeConverter,
    NativeDistributors, NativeDocumentStore, NativeJournalReader, NativeJournalSink,
    NativeLibraryStore, NativePersonalStore, NativePickedFiles, NativeProjectLease,
    NativeRecoveryStore, NativeRoots, NativeVault, NativeVersionHistory, NativeVersionRecorder,
    OpenedLibrary, OsBin, OsKeychain, ScopedFs, open_library, open_server,
};
use signex_library::adapters::database::DatabaseAdapter;
use signex_library::distributors::keyring::KeyringError;
use signex_library::ports::{
    CredentialName, CredentialVault, DistributorService, LibraryStore, MountAccess,
};
use signex_library::{LibraryError, SnxlibManifest};

use super::PortSet;
use crate::config_root::{
    KEYRING_UNUSED_UNDER_OVERRIDE, data_root, is_override_active, user_data_root,
};
#[cfg(any(test, feature = "__internal_tests"))]
use crate::io_ports::BinRefusal;
use crate::io_ports::{Opener, RecycleBin};
use crate::library::database_mounts::{self, DatabaseOpenEnv};

/// The native document store, artifact sink, journal sink, journal reader,
/// version history, version recorder and root store over one set of held
/// roots, the reader of picked files, which holds none, the store of the
/// person's own records, which holds their data folder alone, the store of
/// the recovery copies, which holds its own folder, the distributors, the
/// person's credentials and the runner of library converters.
pub fn native_ports() -> PortSet {
    native_ports_binning_into(RecycleBin::default())
}

/// [`native_ports`] without the version recorder and the converter runner: a
/// headless run opens, creates and commits to no repository, and starts no
/// converter. Where a repository is (a `gitdir:`
/// file, a link, config includes) is the project folder's say, not the
/// caller's. Its personal records live in memory and end with the run; the
/// one it starts with is put in by [`crate::app::Signex::seed_result_record`].
/// Its recovery copies are not in memory: they are kept in the person's
/// recovery folder, as a window run keeps them ([`persons_recovery_store`]).
pub fn headless_ports() -> PortSet {
    let held = Arc::new(ScopedFs::default());
    ports_over(held, RecycleBin::default(), Opener::Refuse)
        .with_personal_store(Box::new(MemoryPersonalStore::new()))
        .with_recovery_store(persons_recovery_store())
}

/// What a volume whose case rule cannot be probed is taken for: the rule of
/// the volumes this host normally has, so a probe that fails now and then
/// gives one answer every time.
pub(crate) const HOST_IGNORES_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// The store of the recovery copies in the person's recovery folder. The
/// first request asks for that folder: a run that builds its ports first may
/// still name another config root (`set_config_root_override`).
pub(crate) fn persons_recovery_store() -> Box<dyn RecoveryStore> {
    let dir = crate::autosave::default_recovery_dir;
    recovery_store_in(dir, crate::app::probe_directory_case)
}

/// The recovery store in the folder `dir` names, where `probe` says whether
/// a volume ignores case and the host's usual rule stands in for it.
fn recovery_store_in(
    dir: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    probe: fn(&std::path::Path) -> Result<Option<bool>, String>,
) -> Box<dyn RecoveryStore> {
    Box::new(NativeRecoveryStore::new(dir, HOST_IGNORES_CASE, probe))
}

/// [`headless_ports`] with the recovery copies in `dir`, a test's own folder,
/// where `probe` says whether a volume ignores case.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) fn ports_keeping_copies_in(
    dir: PathBuf,
    probe: fn(&std::path::Path) -> Result<Option<bool>, String>,
) -> PortSet {
    headless_ports().with_recovery_store(recovery_store_in(move || Some(dir), probe))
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
        .with_recovery_store(persons_recovery_store())
        .with_version_recorder(Box::new(NativeVersionRecorder::new(held)))
        .with_foreign_converter(Box::new(NativeConverter))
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
        .with_personal_store(Box::new(MemoryPersonalStore::new()))
        .with_recovery_store(Box::new(MemoryRecoveryStore::new(|_| None)));
    Ok((ports, epoch))
}

/// Whether a DigiKey client id is present, from the environment or built in.
pub(crate) fn digikey_client_configured() -> bool {
    signex_io_native::digikey_client_configured()
}

/// The distributors over the network, whose sign-in opens `browser`.
pub fn distributors(browser: Opener) -> Box<dyn DistributorService> {
    let browse = move |url: &str| browser.browse(url).map_err(|error| error.to_string());
    let clients = DistributorClients::new(browse, keychain_closed);
    Box::new(NativeDistributors::new(Box::new(clients)))
}

/// The person's credentials in the OS keychain.
pub fn credential_vault() -> Box<dyn CredentialVault> {
    Box::new(NativeVault::new(Box::new(PersonKeychain)))
}

/// Why this run leaves the distributor entries of the keychain alone: it is
/// isolated under a config root of its own.
fn keychain_closed() -> Option<&'static str> {
    is_override_active().then_some(KEYRING_UNUSED_UNDER_OVERRIDE)
}

/// The OS keychain, closed to an isolated run. A library token is the CLI's
/// to keep there in any run.
struct PersonKeychain;

fn refusal_for(name: &CredentialName) -> Option<&'static str> {
    match name {
        CredentialName::LibraryToken { .. } => None,
        CredentialName::MouserKey | CredentialName::DigiKeySignIn => keychain_closed(),
    }
}

impl Keychain for PersonKeychain {
    fn keep(&self, name: &CredentialName, secret: &str) -> Result<(), String> {
        match refusal_for(name) {
            Some(why) => Err(KeyringError::Backend(why.to_owned()).to_string()),
            None => OsKeychain.keep(name, secret),
        }
    }

    fn forget(&self, name: &CredentialName) -> Result<(), String> {
        match refusal_for(name) {
            Some(why) => Err(why.to_owned()),
            None => OsKeychain.forget(name),
        }
    }
}

/// The ports that work in projects, over one set of held roots, and the
/// distributors with the person's credentials, and the libraries. The caller
/// adds the store of the person's own records.
fn ports_over(held: Arc<ScopedFs>, bin: RecycleBin, browser: Opener) -> PortSet {
    PortSet::default()
        .with_document_store(Box::new(
            NativeDocumentStore::new(Arc::clone(&held)).with_bin(Arc::new(bin)),
        ))
        .with_artifact_sink(Box::new(artifact_sink_over(Arc::clone(&held))))
        .with_picked_files(Box::new(NativePickedFiles))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_version_history(Box::new(NativeVersionHistory::new(Arc::clone(&held))))
        .with_store_roots(Box::new(NativeRoots::new(held)))
        .with_distributors(distributors(browser))
        .with_credential_vault(credential_vault())
        .with_library_store(library_store())
}

/// The store the app's libraries are opened through.
pub(crate) fn library_store() -> Box<dyn LibraryStore> {
    Box::new(NativeLibraryStore::new(Box::new(AppLibraries)))
}

/// The artifact sink over `held`, whose granted folder listings say the
/// case rule of the listed folder judged on its own entries, nothing above
/// it read (#4348).
fn artifact_sink_over(held: Arc<ScopedFs>) -> NativeArtifactSink {
    NativeArtifactSink::new(held).with_case_probe(crate::app::probe_folder_case)
}

/// How the app opens a library: a server's only at an origin the person
/// confirmed, with the token of their keychain, and never as a local copy.
struct AppLibraries;

impl LibraryOpener for AppLibraries {
    fn open(&self, path: &Path, access: MountAccess) -> Result<OpenedLibrary, LibraryError> {
        #[cfg(any(test, feature = "__internal_tests"))]
        if let Some(stub) = crate::test_adapter::library::next_stub() {
            return Ok(opened_stub(stub));
        }
        open_library(path, access, |manifest| {
            database_mounts::with_production_env(|env| open_database(path, manifest, env))
        })
    }
}

/// Open the Database library `manifest` names, off the UI thread: the origin
/// must be confirmed, the token comes from the keychain reader, and the server
/// must answer.
pub(crate) fn open_database(
    path: &Path,
    manifest: SnxlibManifest,
    env: &DatabaseOpenEnv<'_>,
) -> Result<Arc<DatabaseAdapter>, LibraryError> {
    database_mounts::ensure_openable(&manifest, path, env)?;
    open_server(path, manifest, env.keychain)
}

#[cfg(any(test, feature = "__internal_tests"))]
fn opened_stub(stub: crate::test_adapter::library::StubLibrary) -> OpenedLibrary {
    use crate::test_adapter::library::StubLibrary;
    match stub {
        StubLibrary::Local(library) => OpenedLibrary::Local {
            library,
            provenance: signex_library::LibraryProvenance::default(),
        },
        #[cfg(test)]
        StubLibrary::Server(server) => OpenedLibrary::Server(server),
    }
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
