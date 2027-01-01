//! The drafts of a kind edited in an editor of its own beside its library: a
//! symbol and a footprint. The editor keeps the unsaved flag itself.

use std::path::{Path, PathBuf};

use super::document_kinds;
use crate::app::state::DocumentState;

/// The library drafts of one kind.
pub(crate) trait LibraryDrafts: Sync {
    /// The file of every draft held, open or parked.
    fn held(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// Is a draft held at `path` whose editor says it has unsaved edits? One
    /// whose save is under way says no: its stored dirty mark stands for it.
    fn has_edits(&self, docs: &DocumentState, path: &Path) -> bool;
}

/// The kinds with library drafts.
pub(crate) fn draft_kinds() -> impl Iterator<Item = &'static dyn LibraryDrafts> {
    (document_kinds().into_iter()).filter_map(|kind| kind.library_drafts())
}
