//! `signex-vcs`: the version-control contracts (ADR-0006, port table).
//! [`VersionHistory`] reads one document at one revision, for the History
//! restore (write-ledger.md, B8), and answers what the History view asks
//! ([`view`]); [`VersionRecorder`] records one document after its write and
//! makes what a person changes in a repository itself ([`change`]).
//! Implementations live in `signex-io-*` crates.

use std::sync::Arc;
use std::time::{Instant, SystemTime};

use signex_io::{EffectScope, Failure, Reply, StoreKey};

pub mod change;
pub mod names;
pub mod repository;
pub mod view;

use change::{
    BranchRead, BranchReadOutcome, BranchSwitch, RepositoryChange, RepositoryChangeOutcome,
    SwitchOutcome,
};
use view::{HistoryRead, HistoryViewOutcome};

/// A read of `document` as `revision` held it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRead {
    pub document: StoreKey,
    /// The revision's id as its history names it (a commit id for git).
    pub revision: String,
    /// As `signex_io::DocumentWrite::deadline`: the read answers
    /// `Failure::TimedOut` once it passed.
    pub deadline: Instant,
}

/// Why a version could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum VersionFailure {
    /// The project keeps no version history that can be opened, and why.
    NoHistory(String),
    /// The history holds no such revision, and why.
    UnknownRevision(String),
    /// The revision does not hold the document as a file.
    NotInRevision,
    /// The document's folder is not there, for example because its drive was
    /// taken out. Said only when that is certain; any other trouble reaching
    /// it is a [`Self::Store`] failure.
    FolderMissing,
    /// The document cannot be reached, or the read failed.
    Store(Failure),
}

impl From<Failure> for VersionFailure {
    fn from(failure: Failure) -> Self {
        Self::Store(failure)
    }
}

/// The document's bytes at the revision, or why they could not be read.
pub type VersionReadOutcome = Result<Vec<u8>, VersionFailure>;

/// When a document was last recorded, or why that could not be read.
pub type LastRecordedOutcome = Result<Option<SystemTime>, VersionFailure>;

/// Reading design history. Recording it is another port (ADR-0006:
/// `VersionRecorder`), so installing this one never grants a commit.
pub trait VersionHistory: Send + Sync {
    /// Read `read.document` at `read.revision` from the history of the bound
    /// root the document lies under, within `scope`'s read confine. Nothing
    /// is written or created.
    fn read(&self, scope: &EffectScope, read: VersionRead, reply: Reply<VersionReadOutcome>);

    /// When the newest version of `document` was recorded, in the history of
    /// the bound root it lies under, within `scope`'s read confine. `None`
    /// when the root has no history, or its newest versions, as many as the
    /// adapter looks through, do not touch the document. Nothing is written
    /// or created.
    fn last_recorded(
        &self,
        scope: &EffectScope,
        document: StoreKey,
        reply: Reply<LastRecordedOutcome>,
    );

    /// Answer `read.query` about the repository `read.document` lies in,
    /// which may be started in a folder above it. The document must lie
    /// within `scope`'s read confine, whose root need not be bound. Nothing
    /// is written or created anywhere. It has no deadline: a long history
    /// takes as long as it takes.
    fn view(&self, scope: &EffectScope, read: HistoryRead, reply: Reply<HistoryViewOutcome>);

    /// Answer what a switch to `read.target` asks first. `read.repository`
    /// is the repository's own folder; it must lie within `scope`'s read
    /// confine, whose root need not be bound. Nothing is written.
    fn on_branch(&self, scope: &EffectScope, read: BranchRead, reply: Reply<BranchReadOutcome>);
}

/// One new version of `document`. It has no deadline: a large file may take
/// long to record, and a version cut off is a version lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRecord {
    pub document: StoreKey,
    pub content: RecordedContent,
    pub message: String,
}

/// What a version records of its document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedContent {
    /// Exactly these bytes, whatever the working file holds by now. Shared
    /// with the write they come from, not copied.
    Bytes(Arc<Vec<u8>>),
    /// The working file as it is when the version is recorded.
    WorkingFile,
    /// The working file, moved there from this key, which the same version
    /// removes.
    MovedFrom(StoreKey),
}

/// What a recording that did not fail came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// The new version's id, as [`VersionRead::revision`] takes it.
    Version(String),
    /// The history's newest version holds the same; none was added.
    Unchanged,
}

/// Why nothing was recorded. The working file is never touched.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotRecorded {
    /// No history is started in this folder, and why: it holds more than
    /// the project (#1205).
    HistoryRefused(String),
    /// The project's history could not be opened or started, and why.
    NoHistory(String),
    /// The history could not take the version, and why.
    Failed(String),
    /// The document cannot be reached within the scope.
    Store(Failure),
}

impl From<Failure> for NotRecorded {
    fn from(failure: Failure) -> Self {
        Self::Store(failure)
    }
}

/// What became of one recording.
pub type RecordOutcome = Result<Recorded, NotRecorded>;

/// Recording design history. Optional: a host without it records nothing,
/// and installing it grants no read of the history.
pub trait VersionRecorder: Send + Sync {
    /// Record `record` in the history of the bound root its document lies
    /// under, within `scope`'s write confine; the first version of a root
    /// without a history starts one. The caller keeps two recordings of one
    /// root from running at once.
    fn record(&self, scope: &EffectScope, record: VersionRecord, reply: Reply<RecordOutcome>);

    /// Make `change`, or leave the folder as it was. The folder must lie
    /// within `scope`'s write confine, whose root need not be bound. It has
    /// no deadline: a first version of a large project takes long.
    fn change(
        &self,
        scope: &EffectScope,
        change: RepositoryChange,
        reply: Reply<RepositoryChangeOutcome>,
    );

    /// Switch the files and the checked out branch, or put them back; what
    /// could not be put back is named. The repository must lie within
    /// `scope`'s write confine, whose root need not be bound. The caller
    /// keeps every other write of the repository's files out meanwhile. It
    /// has no deadline: a switch cut off leaves two branches' files.
    fn switch(&self, scope: &EffectScope, switch: BranchSwitch, reply: Reply<SwitchOutcome>);
}
