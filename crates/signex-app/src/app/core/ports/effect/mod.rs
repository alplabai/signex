//! The effect envelope and `perform`, the core's single dispatcher (ADR-0006,
//! "The effect contract (N10)"). Each 5a slice adds its effect, its result
//! and its port member. The root binds of a project open are the first
//! effects a front end issues; a project tree's symbol open is the first
//! document read, issued through a [`Performer`]; an Export Job package is
//! the first output written (IO grant series S3), as one effect; a
//! person's Ctrl+S of a project sheet is the first document write
//! (write-ledger.md, Stage C).

use signex_commands::admission::RuleId;
use signex_commands::capability::Capability;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, ChangeOutcome, ClearOutputs, DocumentStore,
    DocumentWrite, EffectScope, FileByPathOutcome, FileByPathWrite, FolderListAsk,
    FolderListOutcome, JournalAppend, JournalOutcome, JournalRead, JournalReadOutcome,
    JournalReader, JournalSink, ListOutcome, Made, OperationOutcome, OutputsCleared, PackageWrite,
    PackageWritten, PersonalItem, PersonalReadOutcome, PersonalStore, PersonalWrite,
    PickedFileReader, PickedFileWrite, PickedFolderOutcome, PickedFolderWrite, ProbeOutcome,
    ReadOutcome, RecoveryStore, RemoveEntry, Reply, RetargetEntry, StoreKey, StoreRoots,
    Unsupported, WriteOutcome,
};
use signex_library::ports::{
    ConversionEnd, ConverterFailure, ConverterRun, CredentialChange, CredentialOutcome,
    DistributorOutcome, DistributorRequest, LibraryOutcome, LibraryRequest, LockAsk,
};
use signex_vcs::change::{
    BranchRead, BranchReadOutcome, BranchSwitch, RepositoryChange, RepositoryChangeOutcome,
    SwitchOutcome,
};
use signex_vcs::view::{HistoryRead, HistoryViewOutcome};
use signex_vcs::{
    LastRecordedOutcome, RecordOutcome, RecordedContent, VersionHistory, VersionRead,
    VersionReadOutcome, VersionRecord, VersionRecorder,
};

use super::admission::{Admitted, BindCompletion, BindHolder, Purpose, effect_refusal};
use crate::app::core::project_id::ProjectId;

mod performer;
mod recovery;
mod tool_ports;

pub(crate) use performer::{NotPerformed, Performer};
pub(crate) use recovery::{RecoveryOutcome, RecoveryRequest, RenamedFolder};
use tool_ports::ToolPorts;

/// How long a document save may go unanswered before the runner posts
/// `Overdue` (write-ledger.md, Stage C; decided 2026-12-15, Hakan). A
/// performer waits as long for any effect's answer. The caller starts the
/// limit: the core never reads a clock (ADR-0006, S3).
pub(crate) const SAVE_OVERDUE_AFTER: Duration = Duration::from_secs(30);

/// One IO request the core hands its caller's effect runner.
pub(crate) enum Effect {
    /// Write a whole document when its `Expect` holds.
    WriteDocument(DocumentWrite),
    /// Read the whole document at a key.
    ReadDocument(StoreKey),
    /// Read the one file a person picked, in a folder no root is bound for.
    ReadPickedFile(StoreKey),
    /// List what one folder holds.
    ListFolder(StoreKey),
    /// List the names of what the one folder a picked or command folder
    /// grant names holds, a folder no root is bound for (#4306). Only that
    /// folder itself, one level, names and kinds alone, and above it one
    /// name in each folder (#4348).
    ListGrantedFolder(FolderListAsk),
    /// List the folder of one export no root is bound for, by its path.
    ListFolderByPath(StoreKey),
    /// Read a document as a past revision held it.
    ReadVersion(VersionRead),
    /// Read when a document was last recorded in its project's history.
    ReadLastRecorded(StoreKey),
    /// Ask one thing of the history a document is kept in, for the person
    /// who looks at it.
    ViewHistory(HistoryRead),
    /// Record a document in its project's history.
    RecordVersion(VersionRecord),
    /// Set up a repository, or give it an author, a branch or a tag, for the
    /// person who asked.
    ChangeRepository(RepositoryChange),
    /// Switch a repository's files and checked out branch, for the person
    /// who asked.
    SwitchBranch(BranchSwitch),
    /// Ask what a switch to a branch would change, before it is made.
    ReadBranch(BranchRead),
    /// Make one folder for new documents, in a folder that is there.
    MakeDocumentFolder(StoreKey),
    /// Take back a document or folder the same creation made.
    TakeBack(Made),
    /// Move a document and rewrite what names it, undone inside the call
    /// when the project file's rewrite fails (write-ledger.md, E2).
    RetargetEntry(RetargetEntry),
    /// Rewrite the project file without an entry, then bin its files
    /// (write-ledger.md, E2).
    RemoveEntry(RemoveEntry),
    /// Write an Export Job's package: its folder, files and zip.
    WritePackage(Box<PackageWrite>),
    /// Delete the files of earlier runs a package found in its folder.
    ClearOutputs(ClearOutputs),
    /// Land one output file.
    WriteArtifact(ArtifactWrite),
    /// Land the one file a person picked in a save dialog.
    WritePickedFile(PickedFileWrite),
    /// Land the files of one export in the folder a person picked.
    WritePickedFolder(PickedFolderWrite),
    /// Land the files of one export by their paths: a command's outside
    /// every open project, or a picked folder's that cannot be held.
    WriteFolderByPath(PickedFolderWrite),
    /// Land one export file by its path: a command's outside every open
    /// project, or a picked file whose folder cannot be held.
    WriteFileByPath(FileByPathWrite),
    /// Make an output folder and the missing folders above it.
    MakeArtifactFolder(StoreKey),
    /// Where an output's place really lies and what is there.
    ProbeArtifact(StoreKey),
    /// Append one line to one of a project's journals (IO grant series S4).
    AppendJournal(JournalAppend),
    /// Read one of a project's journals (IO grant series S5a).
    ReadJournal(JournalRead),
    /// Read one of a person's own records (ADR-0006 N11).
    ReadPersonal(PersonalItem),
    /// Write one of a person's own records (ADR-0006 N11).
    WritePersonal(PersonalWrite),
    /// Ask one thing of the store of recovery copies.
    KeepRecovery(RecoveryRequest),
    /// Open, close, read, write or lock one library.
    UseLibrary(LibraryRequest),
    /// Refresh a library's prices, or use the person's account with a
    /// distributor.
    AskDistributor(DistributorRequest),
    /// Keep or forget one of the person's credentials.
    ChangeCredential(CredentialChange),
    /// Run a converter to its end.
    RunConverter(ConverterRun),
    /// Bind a store root for `holder` at a trusted open or a run's start.
    BindRoot { root: StoreKey, holder: BindHolder },
    /// Release a store root when what bound it closes.
    ReleaseRoot(StoreKey),
    /// Move `project`'s store root after a rename the person authorised.
    RebindRoot {
        from: StoreKey,
        to: StoreKey,
        project: ProjectId,
    },
    #[cfg(test)]
    Probe(u32),
    /// The probe as a write, so the issuing check has a write to refuse.
    #[cfg(test)]
    ProbeWrite(u32),
}

/// What one effect completed with. `Lost` arrives as the reply's error.
pub(crate) enum EffectResult {
    /// The effect names an optional port the shell did not install.
    Unsupported(Unsupported),
    /// A document write's outcome.
    WriteDocument(WriteOutcome),
    /// A document read's bytes, or why the store could not read them.
    ReadDocument(ReadOutcome),
    /// What a folder holds, or why the store could not list it.
    FolderListed(ListOutcome),
    /// What a granted folder holds and where it really lies, or why it
    /// could not be listed (#4306, #4344).
    GrantedFolderListed(FolderListOutcome),
    /// A document's bytes at a past revision, or why they could not be read.
    VersionRead(VersionReadOutcome),
    /// When a document was last recorded, or why that could not be read.
    LastRecorded(LastRecordedOutcome),
    /// What a document's history was asked, or why it could not be read.
    HistoryViewed(HistoryViewOutcome),
    /// The version recorded, or why none was.
    VersionRecorded(RecordOutcome),
    /// Whether a repository was changed, and why not.
    RepositoryChanged(RepositoryChangeOutcome),
    /// The branch now checked out, or why none was.
    BranchSwitched(SwitchOutcome),
    /// What a switch asked of its branch, or why it cannot be made.
    BranchRead(BranchReadOutcome),
    /// Whether a document folder was made, or a creation taken back.
    DocumentsChanged(ChangeOutcome),
    /// What a retarget or a removal did, key by key.
    PathOperation(OperationOutcome),
    /// What of a package was written, and why it stopped if it did.
    PackageWritten(Box<PackageWritten>),
    /// Which files of earlier runs were deleted, and where that stopped.
    OutputsCleared(OutputsCleared),
    /// An output written or its folder made, or why not.
    ArtifactWritten(ArtifactOutcome),
    /// The files of an export into a picked folder, or by path into a
    /// command's, landed, or where it stopped.
    PickedFolderWritten(PickedFolderOutcome),
    /// An export file landed by its path, or why not.
    FileByPathWritten(FileByPathOutcome),
    /// An output place's placement, or why it cannot be named.
    ArtifactProbed(ProbeOutcome),
    /// A journal line appended, or why not.
    JournalAppended(JournalOutcome),
    /// A journal's bytes, none, or why it could not be read.
    JournalRead(JournalReadOutcome),
    /// A personal record, none, or why it could not be read.
    PersonalRead(PersonalReadOutcome),
    /// A personal record's write outcome.
    PersonalWritten(WriteOutcome),
    /// What the store of recovery copies answered.
    RecoveryAnswered(RecoveryOutcome),
    /// What a library request answered.
    LibraryAnswered(LibraryOutcome),
    /// What a distributor request answered.
    DistributorAnswered(DistributorOutcome),
    /// Whether a credential was kept or forgotten.
    CredentialChanged(CredentialOutcome),
    /// How a converter run ended.
    ConverterEnded(Result<ConversionEnd, ConverterFailure>),
    /// A bind or rebind's answer, which only `perform` records.
    RootBound(BindCompletion),
    RootReleased(bool),
    #[cfg(test)]
    Probe(u32),
}

/// A port every configurator must install (ADR-0006, port table:
/// "Required: yes").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredPort {
    DocumentStore,
    StoreRoots,
    JournalSink,
    JournalReader,
    PersonalStore,
    RecoveryStore,
}

/// A configurator left out a required port: the shell refuses to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingPort(pub RequiredPort);

impl fmt::Display for MissingPort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let port = match self.0 {
            RequiredPort::DocumentStore => "DocumentStore",
            RequiredPort::StoreRoots => "StoreRoots",
            RequiredPort::JournalSink => "JournalSink",
            RequiredPort::JournalReader => "JournalReader",
            RequiredPort::PersonalStore => "PersonalStore",
            RequiredPort::RecoveryStore => "RecoveryStore",
        };
        write!(f, "the required port {port} is not installed")
    }
}

impl std::error::Error for MissingPort {}

/// The ports a configurator hands in (`crate::configure`). Holds nothing
/// but ports: no scope, capability or confine can be configured.
#[derive(Default)]
pub struct PortSet {
    document_store: Option<Box<dyn DocumentStore>>,
    store_roots: Option<Box<dyn StoreRoots>>,
    artifact_sink: Option<Box<dyn ArtifactSink>>,
    picked_files: Option<Box<dyn PickedFileReader>>,
    journal_sink: Option<Box<dyn JournalSink>>,
    journal_reader: Option<Box<dyn JournalReader>>,
    personal_store: Option<Box<dyn PersonalStore>>,
    recovery_store: Option<Box<dyn RecoveryStore>>,
    version_history: Option<Box<dyn VersionHistory>>,
    version_recorder: Option<Box<dyn VersionRecorder>>,
    tools: ToolPorts,
}

impl PortSet {
    /// The store of the person's own records (ADR-0006 N11).
    #[must_use]
    pub fn with_personal_store(self, store: Box<dyn PersonalStore>) -> Self {
        Self {
            personal_store: Some(store),
            ..self
        }
    }

    #[must_use]
    pub fn with_journal_reader(self, reader: Box<dyn JournalReader>) -> Self {
        Self {
            journal_reader: Some(reader),
            ..self
        }
    }

    #[must_use]
    pub fn with_journal_sink(self, sink: Box<dyn JournalSink>) -> Self {
        Self {
            journal_sink: Some(sink),
            ..self
        }
    }

    #[must_use]
    pub fn with_document_store(self, store: Box<dyn DocumentStore>) -> Self {
        Self {
            document_store: Some(store),
            ..self
        }
    }

    #[must_use]
    pub fn with_store_roots(self, roots: Box<dyn StoreRoots>) -> Self {
        Self {
            store_roots: Some(roots),
            ..self
        }
    }

    /// The set with its journal sink handed to `wrap`, for a test that
    /// answers some appends itself.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn wrap_journal_sink(
        self,
        wrap: impl FnOnce(Box<dyn JournalSink>) -> Box<dyn JournalSink>,
    ) -> Self {
        Self {
            journal_sink: self.journal_sink.map(wrap),
            ..self
        }
    }

    /// The set with its root store handed to `wrap`, for the test adapter,
    /// which also binds folders that are not there.
    #[cfg(any(test, feature = "__internal_tests"))]
    #[must_use]
    pub(crate) fn wrap_store_roots(
        self,
        wrap: impl FnOnce(Box<dyn StoreRoots>) -> Box<dyn StoreRoots>,
    ) -> Self {
        Self {
            store_roots: self.store_roots.map(wrap),
            ..self
        }
    }

    /// The set with its document store handed to `wrap`, for the test
    /// adapter, which records the writes and leaves the rest to it.
    #[cfg(any(test, feature = "__internal_tests"))]
    #[must_use]
    pub(crate) fn wrap_document_store(
        self,
        wrap: impl FnOnce(Box<dyn DocumentStore>) -> Box<dyn DocumentStore>,
    ) -> Self {
        Self {
            document_store: self.document_store.map(wrap),
            ..self
        }
    }

    /// The optional `ArtifactSink` (ADR-0006, port table: "Required: no").
    #[must_use]
    pub fn with_artifact_sink(self, sink: Box<dyn ArtifactSink>) -> Self {
        Self {
            artifact_sink: Some(sink),
            ..self
        }
    }

    /// The optional `PickedFileReader` (ADR-0006, port table: "Required: no").
    #[must_use]
    pub fn with_picked_files(self, reader: Box<dyn PickedFileReader>) -> Self {
        Self {
            picked_files: Some(reader),
            ..self
        }
    }

    /// The optional `VersionHistory` (ADR-0006, port table: "Required: no").
    #[must_use]
    pub fn with_version_history(self, history: Box<dyn VersionHistory>) -> Self {
        Self {
            version_history: Some(history),
            ..self
        }
    }

    /// The optional `VersionRecorder` (ADR-0006, port table: "Required: no").
    /// A host without it records no project commit.
    #[must_use]
    pub fn with_version_recorder(self, recorder: Box<dyn VersionRecorder>) -> Self {
        Self {
            version_recorder: Some(recorder),
            ..self
        }
    }
}

/// The ports the configurator installed; the runner passes them to each
/// `perform` call. Never a field of `AppCore`. Every required port is
/// present by construction ([`InstalledPorts::install`]); an optional port
/// is an `Option` member, added by the slice that needs it.
pub(crate) struct InstalledPorts {
    document_store: Box<dyn DocumentStore>,
    store_roots: Box<dyn StoreRoots>,
    artifact_sink: Option<Box<dyn ArtifactSink>>,
    picked_files: Option<Box<dyn PickedFileReader>>,
    journal_sink: Box<dyn JournalSink>,
    journal_reader: Box<dyn JournalReader>,
    personal_store: Box<dyn PersonalStore>,
    recovery_store: Box<dyn RecoveryStore>,
    version_history: Option<Box<dyn VersionHistory>>,
    /// Behind a lock so a host made headless loses it for good, a worker's
    /// clone of these ports included.
    version_recorder: Mutex<Option<Arc<dyn VersionRecorder>>>,
    tools: ToolPorts,
    #[cfg(test)]
    probe: Option<Box<dyn tests::ProbePort>>,
}

impl InstalledPorts {
    /// Install `set`, or name the first required port it lacks.
    pub(crate) fn install(set: PortSet) -> Result<Self, MissingPort> {
        let PortSet {
            document_store,
            store_roots,
            artifact_sink,
            picked_files,
            journal_sink,
            journal_reader,
            personal_store,
            recovery_store,
            version_history,
            version_recorder,
            tools,
        } = set;
        Ok(Self {
            document_store: document_store.ok_or(MissingPort(RequiredPort::DocumentStore))?,
            store_roots: store_roots.ok_or(MissingPort(RequiredPort::StoreRoots))?,
            journal_sink: journal_sink.ok_or(MissingPort(RequiredPort::JournalSink))?,
            journal_reader: journal_reader.ok_or(MissingPort(RequiredPort::JournalReader))?,
            personal_store: personal_store.ok_or(MissingPort(RequiredPort::PersonalStore))?,
            recovery_store: recovery_store.ok_or(MissingPort(RequiredPort::RecoveryStore))?,
            artifact_sink,
            picked_files,
            version_history,
            version_recorder: Mutex::new(version_recorder.map(Arc::from)),
            tools,
            #[cfg(test)]
            probe: None,
        })
    }

    /// The recorder, if this host records project commits. A clone, so a
    /// long commit holds no lock.
    fn version_recorder(&self) -> Option<Arc<dyn VersionRecorder>> {
        let recorder = self.version_recorder.lock();
        recorder.unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(crate) fn records_versions(&self) -> bool {
        self.version_recorder().is_some()
    }

    /// Take the recorder away: a headless run commits nothing.
    pub(crate) fn drop_version_recorder(&self) {
        let recorder = self.version_recorder.lock();
        *recorder.unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// An effect issued within its command's admitted capability and target,
/// with the scope that command's stamp carries: the only thing `perform`
/// takes, and only [`Effect::issue`] makes one (ADR-0008 D7).
pub(crate) struct Issued {
    effect: Effect,
    scope: EffectScope,
}

/// Why [`Effect::issue`] refused an effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IssueRefused {
    /// It needs more than the admitted row's capability, or the stamp was
    /// not made for it (ADR-0008 D7).
    Rule(RuleId),
    /// It names a key outside the target its command was admitted for.
    OutsideTarget(StoreKey),
}

impl fmt::Display for IssueRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rule(rule) => write!(f, "not admitted ({})", rule.name()),
            Self::OutsideTarget(key) => {
                write!(f, "{key} lies outside what the command was admitted for")
            }
        }
    }
}

/// Effects and results cross to the runner's thread, and the installed ports
/// are shared by every runner thread, so a port trait needs `Send + Sync`.
const fn assert_send<T: Send>() {}
const fn assert_send_sync<T: Send + Sync>() {}
const _: () = {
    assert_send::<Effect>();
    assert_send::<Issued>();
    assert_send::<EffectResult>();
    assert_send_sync::<InstalledPorts>();
};

impl Effect {
    /// The listing of the granted folder `folder`, asking for the files
    /// named after the folders above as an export asks.
    #[cfg(test)]
    pub(crate) fn list_granted(folder: StoreKey) -> Self {
        Self::ListGrantedFolder(FolderListAsk {
            folder,
            named_after: "snxlib".into(),
        })
    }

    /// The capability group an effect of this kind needs (ADR-0008 D7).
    pub(crate) const fn needs(&self) -> Capability {
        match *self {
            Self::UseLibrary(ref request) if !request.writes() => Capability::Read,
            Self::KeepRecovery(ref request) => request.needs(),
            Self::UseLibrary(_)
            | Self::AskDistributor(_)
            | Self::ChangeCredential(_)
            | Self::RunConverter(_)
            | Self::WriteDocument(_)
            | Self::MakeDocumentFolder(_)
            | Self::TakeBack(_)
            | Self::RetargetEntry(_)
            | Self::RecordVersion(_)
            | Self::ChangeRepository(_)
            | Self::SwitchBranch(_)
            | Self::AppendJournal(_)
            | Self::WritePersonal(_) => Capability::Save,
            Self::RemoveEntry(_) | Self::ClearOutputs(_) => Capability::Delete,
            Self::WritePackage(_)
            | Self::WriteArtifact(_)
            | Self::WritePickedFile(_)
            | Self::WritePickedFolder(_)
            | Self::WriteFolderByPath(_)
            | Self::WriteFileByPath(_)
            | Self::MakeArtifactFolder(_) => Capability::Export,
            // A read; holding a folder open reads and writes nothing.
            Self::ReadDocument(_)
            | Self::ReadPickedFile(_)
            | Self::ListFolder(_)
            | Self::ListGrantedFolder(_)
            | Self::ListFolderByPath(_)
            | Self::ReadVersion(_)
            | Self::ReadLastRecorded(_)
            | Self::ViewHistory(_)
            | Self::ReadBranch(_)
            | Self::ReadJournal(_)
            | Self::ReadPersonal(_)
            | Self::ProbeArtifact(_)
            | Self::BindRoot { .. }
            | Self::ReleaseRoot(_)
            | Self::RebindRoot { .. } => Capability::Read,
            #[cfg(test)]
            Self::Probe(_) => Capability::Read,
            #[cfg(test)]
            Self::ProbeWrite(_) => Capability::Save,
        }
    }

    /// What a stamp must be for to issue this effect: a root's lifecycle
    /// only under a person's root grant, a folder's files by path only under
    /// the two folder grants, one file by path only under a picked file's or
    /// a command folder's (the picked file's alone when it replaces a link),
    /// its listing by path only under a listing's own, a
    /// library's requests and its price refresh under a command's stamp or a
    /// library's own, an editor's row lock under those and its own,
    /// everything else only under a command's stamp.
    const fn purposes(&self) -> &'static [Purpose] {
        match *self {
            Self::BindRoot { .. } | Self::ReleaseRoot(_) | Self::RebindRoot { .. } => {
                &[Purpose::RootLifecycle]
            }
            Self::AppendJournal(_) => &[Purpose::JournalAppend],
            Self::ReadJournal(_) => &[Purpose::JournalRead],
            Self::ReadPersonal(_) | Self::WritePersonal(_) => &[Purpose::PersonalRecord],
            Self::KeepRecovery(_) => &[Purpose::RecoveryCopy],
            Self::WritePickedFile(_) => &[Purpose::PickedFile],
            Self::WritePickedFolder(_) => &[Purpose::PickedFolder],
            Self::ReadPickedFile(_) => &[Purpose::PickedRead],
            Self::WriteFolderByPath(_) | Self::ListGrantedFolder(_) => {
                &[Purpose::PickedFolder, Purpose::CommandFolder]
            }
            // A command's export never replaces a link.
            Self::WriteFileByPath(FileByPathWrite {
                replaces_link: true,
                ..
            }) => &[Purpose::PickedFile],
            Self::WriteFileByPath(_) => &[Purpose::PickedFile, Purpose::CommandFolder],
            Self::ListFolderByPath(_) => &[Purpose::FolderListing],
            Self::RemoveEntry(_) => &[Purpose::Delete],
            Self::ClearOutputs(_) => &[Purpose::ClearOutputs],
            Self::RecordVersion(_) | Self::ReadLastRecorded(_) => &[Purpose::VersionRecord],
            Self::ViewHistory(_) => &[Purpose::HistoryView],
            Self::ChangeRepository(_) | Self::SwitchBranch(_) | Self::ReadBranch(_) => {
                &[Purpose::RepositoryWrite]
            }
            Self::UseLibrary(LibraryRequest::Lock {
                ask:
                    LockAsk::Take(_)
                    | LockAsk::Renew(_)
                    | LockAsk::ReleaseWithNextWrite(_)
                    | LockAsk::Release(_),
                ..
            }) => &[Purpose::Command, Purpose::Library, Purpose::RowLock],
            Self::UseLibrary(_) | Self::AskDistributor(DistributorRequest::Refresh { .. }) => {
                &[Purpose::Command, Purpose::Library]
            }
            Self::AskDistributor(
                DistributorRequest::TestKey { .. } | DistributorRequest::SignIn { .. },
            ) => &[Purpose::Distributor],
            Self::ChangeCredential(_) => &[Purpose::Credentials],
            Self::RunConverter(_) => &[Purpose::Converter],
            Self::RetargetEntry(_)
            | Self::WriteDocument(_)
            | Self::ReadDocument(_)
            | Self::ListFolder(_)
            | Self::ReadVersion(_)
            | Self::MakeDocumentFolder(_)
            | Self::TakeBack(_)
            | Self::WritePackage(_)
            | Self::WriteArtifact(_)
            | Self::MakeArtifactFolder(_)
            | Self::ProbeArtifact(_) => &[Purpose::Command],
            #[cfg(test)]
            Self::Probe(_) | Self::ProbeWrite(_) => &[Purpose::Command],
        }
    }

    /// The store keys this effect touches.
    fn keys(&self) -> Vec<&StoreKey> {
        match self {
            Self::WriteDocument(write) => vec![&write.key],
            Self::ReadVersion(read) => vec![&read.document],
            Self::ViewHistory(read) => vec![&read.document],
            Self::ChangeRepository(change) => vec![&change.folder],
            Self::SwitchBranch(switch) => vec![&switch.repository],
            Self::ReadBranch(read) => vec![&read.repository],
            Self::RecordVersion(record) => match &record.content {
                RecordedContent::MovedFrom(from) => vec![&record.document, from],
                RecordedContent::Bytes(_) | RecordedContent::WorkingFile => {
                    vec![&record.document]
                }
            },
            // What lies below the folder, the zip of a release included, is
            // named by the store and held to the folder there.
            Self::WritePackage(write) => std::iter::once(&write.folder)
                .chain(write.zip.as_ref().and_then(|zip| zip.beside.as_ref()))
                .collect(),
            Self::ClearOutputs(clear) => clear.files.iter().map(|file| &file.key).collect(),
            Self::WriteArtifact(write) => vec![&write.key],
            Self::WriteFileByPath(write) => vec![&write.file.key],
            Self::WritePickedFile(write) => vec![&write.file.key],
            Self::WritePickedFolder(write) | Self::WriteFolderByPath(write) => {
                std::iter::once(&write.folder)
                    .chain(write.files.iter().map(|file| &file.key))
                    .collect()
            }
            Self::AppendJournal(append) => vec![&append.project],
            Self::ReadJournal(read) => vec![&read.project],
            Self::ReadPersonal(at) => vec![&at.item],
            Self::WritePersonal(write) => vec![&write.at.item],
            Self::KeepRecovery(request) => request.keys(),
            Self::TakeBack(made) => vec![made.key()],
            Self::RetargetEntry(retarget) => retarget.keys(),
            Self::RemoveEntry(removal) => removal.keys(),
            Self::UseLibrary(request) => request.keys(),
            Self::AskDistributor(request) => request.library().into_iter().collect(),
            Self::RunConverter(run) => vec![&run.output],
            Self::ChangeCredential(_) => Vec::new(),
            Self::ListGrantedFolder(ask) => vec![&ask.folder],
            Self::ReadDocument(key)
            | Self::ReadPickedFile(key)
            | Self::ReadLastRecorded(key)
            | Self::ListFolder(key)
            | Self::ListFolderByPath(key)
            | Self::MakeDocumentFolder(key)
            | Self::MakeArtifactFolder(key)
            | Self::ProbeArtifact(key)
            | Self::ReleaseRoot(key) => vec![key],
            Self::BindRoot { root, .. } => vec![root],
            Self::RebindRoot { from, to, .. } => vec![from, to],
            #[cfg(test)]
            Self::Probe(_) | Self::ProbeWrite(_) => Vec::new(),
        }
    }

    /// Issues this effect under `admitted`. Refused here, so it never
    /// reaches `perform`: an effect whose kind needs more than the admitted
    /// row's capability, or that the stamp was not made for (a root effect
    /// under a command's stamp, a write under a root grant;
    /// `effect-exceeds-capability`, ADR-0008 D7), and one that names a key
    /// outside the stamp's target, so one stamp never reaches past the
    /// operation it was admitted for.
    pub(crate) fn issue(self, admitted: &Admitted) -> Result<Issued, IssueRefused> {
        if !self.purposes().contains(&admitted.purpose()) {
            return Err(IssueRefused::Rule(RuleId::EffectExceedsCapability));
        }
        if let Some(rule) = effect_refusal(admitted.capability(), self.needs()) {
            return Err(IssueRefused::Rule(rule));
        }
        // A journal read stamp is for one journal of its project.
        if let Self::ReadJournal(read) = &self
            && admitted
                .journal_read_kind()
                .is_some_and(|kind| kind != read.kind)
        {
            return Err(IssueRefused::Rule(RuleId::EffectExceedsCapability));
        }
        // A granted folder's listing is of that folder itself, never of a
        // folder below it (#4306).
        if let Self::ListGrantedFolder(ask) = &self
            && admitted.granted_folder() != Some(&ask.folder)
        {
            return Err(IssueRefused::OutsideTarget(ask.folder.clone()));
        }
        // A personal record's stamp is for one kind of its project.
        let personal = match &self {
            Self::ReadPersonal(at) => Some(&at.kind),
            Self::WritePersonal(write) => Some(&write.at.kind),
            _ => None,
        };
        if personal != admitted.personal_kind() {
            return Err(IssueRefused::Rule(RuleId::EffectExceedsCapability));
        }
        if let Some(outside) = self.keys().into_iter().find(|key| !admitted.holds(key)) {
            return Err(IssueRefused::OutsideTarget(outside.clone()));
        }
        Ok(Issued {
            effect: self,
            scope: admitted.scope().clone(),
        })
    }
}

/// Turns one issued effect into one port call, passing the scope admission
/// stamped, and hands the port a reply that completes `reply`. Takes no
/// `&AppCore` and touches no core state.
pub(crate) fn perform(ports: &InstalledPorts, effect: Issued, reply: Reply<EffectResult>) {
    let Issued { effect, scope } = effect;
    let scope = &scope;
    match effect {
        Effect::WriteDocument(write) => {
            ports
                .document_store
                .write(scope, write, reply.map(EffectResult::WriteDocument));
        }
        Effect::ReadDocument(key) => {
            ports
                .document_store
                .read(scope, key, reply.map(EffectResult::ReadDocument));
        }
        Effect::ListFolder(folder) => {
            let reply = reply.map(EffectResult::FolderListed);
            ports.document_store.list(scope, folder, reply);
        }
        Effect::ReadPickedFile(file) => match &ports.picked_files {
            Some(reader) => reader.read_picked(scope, file, reply.map(EffectResult::ReadDocument)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ListFolderByPath(folder) => match &ports.artifact_sink {
            Some(sink) => {
                sink.list_folder_by_path(scope, folder, reply.map(EffectResult::FolderListed));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ReadVersion(read) => match &ports.version_history {
            Some(history) => history.read(scope, read, reply.map(EffectResult::VersionRead)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ReadLastRecorded(document) => match &ports.version_history {
            Some(history) => {
                history.last_recorded(scope, document, reply.map(EffectResult::LastRecorded));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ViewHistory(read) => match &ports.version_history {
            Some(history) => history.view(scope, read, reply.map(EffectResult::HistoryViewed)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::RecordVersion(record) => match ports.version_recorder() {
            Some(recorder) => {
                recorder.record(scope, record, reply.map(EffectResult::VersionRecorded));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ChangeRepository(change) => match ports.version_recorder() {
            Some(recorder) => {
                recorder.change(scope, change, reply.map(EffectResult::RepositoryChanged));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::SwitchBranch(switch) => match ports.version_recorder() {
            Some(recorder) => {
                recorder.switch(scope, switch, reply.map(EffectResult::BranchSwitched));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ReadBranch(read) => match &ports.version_history {
            Some(history) => history.on_branch(scope, read, reply.map(EffectResult::BranchRead)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::MakeDocumentFolder(folder) => {
            ports.document_store.make_folder(
                scope,
                folder,
                reply.map(EffectResult::DocumentsChanged),
            );
        }
        Effect::TakeBack(made) => {
            ports
                .document_store
                .take_back(scope, made, reply.map(EffectResult::DocumentsChanged));
        }
        Effect::RetargetEntry(retarget) => {
            let reply = reply.map(EffectResult::PathOperation);
            ports.document_store.retarget_entry(scope, retarget, reply);
        }
        Effect::RemoveEntry(removal) => {
            let reply = reply.map(EffectResult::PathOperation);
            ports.document_store.remove_entry(scope, removal, reply);
        }
        Effect::WritePackage(write) => match &ports.artifact_sink {
            Some(sink) => {
                let reply = reply.map(|done| EffectResult::PackageWritten(Box::new(done)));
                sink.write_package(scope, *write, reply);
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ClearOutputs(clear) => match &ports.artifact_sink {
            Some(sink) => {
                sink.clear_outputs(scope, clear, reply.map(EffectResult::OutputsCleared));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::WriteArtifact(write) => match &ports.artifact_sink {
            Some(sink) => sink.write(scope, write, reply.map(EffectResult::ArtifactWritten)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::WritePickedFile(write) => match &ports.artifact_sink {
            Some(sink) => sink.write_picked(scope, write, reply.map(EffectResult::ArtifactWritten)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::WritePickedFolder(write) => match &ports.artifact_sink {
            Some(sink) => {
                let reply = reply.map(EffectResult::PickedFolderWritten);
                sink.write_picked_folder(scope, write, reply);
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::WriteFolderByPath(write) => match &ports.artifact_sink {
            Some(sink) => {
                let reply = reply.map(EffectResult::PickedFolderWritten);
                sink.write_folder_by_path(scope, write, reply);
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ListGrantedFolder(ask) => match &ports.artifact_sink {
            Some(sink) => {
                let reply = reply.map(EffectResult::GrantedFolderListed);
                sink.list_folder(scope, ask, reply);
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::WriteFileByPath(write) => match &ports.artifact_sink {
            Some(sink) => {
                let reply = reply.map(EffectResult::FileByPathWritten);
                sink.write_file_by_path(scope, write, reply);
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::MakeArtifactFolder(folder) => match &ports.artifact_sink {
            Some(sink) => sink.make_folder(scope, folder, reply.map(EffectResult::ArtifactWritten)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::ProbeArtifact(key) => match &ports.artifact_sink {
            Some(sink) => sink.probe(scope, key, reply.map(EffectResult::ArtifactProbed)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        Effect::AppendJournal(append) => {
            ports
                .journal_sink
                .append(scope, append, reply.map(EffectResult::JournalAppended));
        }
        Effect::ReadJournal(read) => {
            ports
                .journal_reader
                .read(scope, read, reply.map(EffectResult::JournalRead));
        }
        Effect::ReadPersonal(at) => {
            let reply = reply.map(EffectResult::PersonalRead);
            ports.personal_store.read(scope, at, reply);
        }
        Effect::WritePersonal(write) => {
            let reply = reply.map(EffectResult::PersonalWritten);
            ports.personal_store.write(scope, write, reply);
        }
        Effect::KeepRecovery(request) => request.perform(&*ports.recovery_store, scope, reply),
        Effect::UseLibrary(request) => ports.tools.use_library(scope, request, reply),
        Effect::AskDistributor(request) => ports.tools.ask_distributor(scope, request, reply),
        Effect::ChangeCredential(change) => ports.tools.change_credential(scope, change, reply),
        Effect::RunConverter(run) => ports.tools.run_converter(scope, run, reply),
        Effect::BindRoot { root, holder } => {
            let reply = bind_reply(reply, holder, root.clone());
            ports.store_roots.bind(scope, root, reply);
        }
        Effect::ReleaseRoot(root) => {
            ports
                .store_roots
                .release(scope, root, reply.map(EffectResult::RootReleased));
        }
        Effect::RebindRoot { from, to, project } => {
            let reply = bind_reply(reply, BindHolder::Project(project), to.clone());
            ports.store_roots.rebind(scope, from, to, reply);
        }
        #[cfg(test)]
        Effect::Probe(input) | Effect::ProbeWrite(input) => match &ports.probe {
            Some(port) => port.probe(scope, input, reply.map(EffectResult::Probe)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
    }
}

/// The reply a root store answers a bind of `root` for `holder` through:
/// its answer becomes `perform`'s completion.
fn bind_reply(
    reply: Reply<EffectResult>,
    holder: BindHolder,
    root: StoreKey,
) -> Reply<signex_io::BindOutcome> {
    reply.map(move |outcome| EffectResult::RootBound(BindCompletion::of(holder, root, outcome)))
}

#[cfg(test)]
pub(crate) mod recovery_tests;
// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod tests;
