//! What a kind keeps, beside the stored dirty marks, of the state its file
//! holds. The marks every kind shares, and when they go, are in
//! `state/dirty.rs`.

use std::path::Path;

use super::document_kinds;
use crate::app::state::DocumentState;

/// The saved state of a kind that keeps one. A document of another kind at
/// the path is left as it is.
pub(crate) trait SavedMarks: Sync {
    /// For a kind whose history alone says it: is the document at `path` as
    /// it was last saved or read?
    fn is_at_save_point(&self, docs: &DocumentState, path: &Path) -> Option<bool>;

    /// The file at `path` holds what is on screen: Undo and Redo back to
    /// this state read clean.
    fn mark_saved(&self, docs: &mut DocumentState, path: &Path);

    /// The stored marks of `path` go, by a save or a discard: clear what
    /// this kind keeps beside them. The save point stays where it is.
    fn clear_marks(&self, docs: &mut DocumentState, path: &Path);
}

/// The kinds that keep a saved state.
pub(crate) fn saved_marks() -> impl Iterator<Item = &'static dyn SavedMarks> {
    (document_kinds().into_iter()).filter_map(|kind| kind.saved_marks())
}
