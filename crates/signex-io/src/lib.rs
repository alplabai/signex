//! The IO contracts the application core drives (ADR-0006, "Crates of the IO
//! path"). A leaf crate: no IO, no clock read, no thread, no runtime, so it
//! builds for wasm32-unknown-unknown. The adapters that do the IO live in the
//! `signex-io-<env>` crates.

mod artifact_sink;
mod content_hash;
mod document_store;
mod expect;
mod extension_id;
mod journal_reader;
mod journal_sink;
mod package_write;
mod path_operation;
mod personal_store;
#[cfg(feature = "test-support")]
pub mod personal_store_conformance;
mod picked_file_reader;
mod project_lease;
mod reply;
mod scope;
mod store_key;
mod store_roots;
mod version_token;
mod write_outcome;

pub use artifact_sink::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, FileByPathOutcome, FileByPathWrite,
    FileNotWritten, NotLanded, PickedFileWrite, PickedFolderOutcome, PickedFolderWrite, PlaceKind,
    Placement, ProbeOutcome,
};
pub use content_hash::ContentHash;
pub use document_store::{
    ChangeOutcome, DocumentStore, DocumentWrite, ListOutcome, Listed, ListedKind, Made,
    ReadOutcome, StoreCapabilities,
};
pub use expect::Expect;
pub use extension_id::{EXTENSION_NAME_MAX_LEN, ExtensionId, ExtensionIdError, ExtensionNamespace};
pub use journal_reader::{JOURNAL_MAX_READ_BYTES, JournalRead, JournalReadOutcome, JournalReader};
pub use journal_sink::{
    AppendCutoff, Appended, JOURNAL_FOLDER, JOURNAL_LOCK_FILE, JOURNAL_MAX_LINE_BYTES,
    JOURNAL_MIN_LINE_BYTES, JournalAppend, JournalKind, JournalOutcome, JournalSink, NotAppended,
};
pub use package_write::{
    ClearOutputs, ClearRefusal, NotCleared, OldFile, OutputsCleared, PackageClear, PackageFile,
    PackageStep, PackageStop, PackageWrite, PackageWritten, PackageZip,
};
pub use path_operation::{
    Destination, DiskState, EndReason, MoveIntent, NotDone, Observed, OperationOutcome,
    RemoveEntry, RetargetEntry, Rewrite, ToBin,
};
pub use personal_store::{
    Locality, PersonalItem, PersonalKind, PersonalReadOutcome, PersonalRecord, PersonalStore,
    PersonalWrite,
};
pub use picked_file_reader::PickedFileReader;
pub use project_lease::{
    ChannelAccess, ChannelToken, LeaseFence, OpenProjects, ProjectClaim, ProjectHold,
    ProjectHolder, ProjectLease, RunningApp,
};
pub use reply::{Lost, Reply, Unsupported, answer_inline};
pub use scope::{ActorId, BindEpoch, Confine, ConfineError, EffectScope, OriginClass};
pub use store_key::{SeparatorRule, StoreKey, StoreKeyError};
pub use store_roots::{BindOutcome, BindRefusal, StoreRoots};
pub use version_token::VersionToken;
pub use write_outcome::{Failure, WriteOutcome};
