//! A document's content changed: which one, what changed, and why.

use std::path::PathBuf;

use signex_engine::DocumentPatch;

/// Why a document changed. A history step (undo, redo) can bring back an
/// older embedded library symbol, so the library drift check follows it; an
/// edit does not. An agent's revert settles as an `Edit` and asks for that
/// check itself; its reply says `step` (`agent::as_step_events`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeCause {
    Edit,
    Step,
}

/// The document at `path` changed by `patch` (the engine's own fact,
/// `signex_engine::DocumentPatch`, #2445).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentChanged {
    pub(crate) path: PathBuf,
    pub(crate) patch: DocumentPatch,
    pub(crate) cause: ChangeCause,
}
