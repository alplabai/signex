//! Debounced, off-thread persistence building blocks shared by the dock
//! layout and the search-box preferences (#692, #859).

mod debounced;
mod disk_baseline;
mod document_save;
mod primitive_save;
mod project_save;
mod search_prefs;

pub use debounced::{DebouncedStore, DebouncedSync, PendingWrite, WriteBarrier};
pub use disk_baseline::{ContentHash, DiskDrift, DiskRead, drift_from};
pub use document_save::{
    AskedSave, AtomicFileSink, DocumentSaveDone, DocumentSaveJob, DocumentSaves, DocumentSink,
    InFlight, Landing, QueuedAfter, SameFile, SaveBarrier, SaveClaim, SaveOutcome, SeenVersion,
    SharedBytes, hold_claimed, run_for_a_person,
};
pub use primitive_save::{
    PrimitiveConflict, PrimitiveSaveDone, PrimitiveSaveOutcome, PrimitiveWritten, SaveAsOrigin,
    WrittenContainer,
};
pub use project_save::{LibraryCreated, ProjectSaveDone, ProjectWritePlan, run_project_write};
pub use search_prefs::{
    SEARCH_PREFS_SAVE_DEBOUNCE, SearchPrefsChange, SearchPrefsMsg, SearchPrefsSync,
    SearchPrefsWrite,
};

#[cfg(test)]
pub(crate) mod run_task;
