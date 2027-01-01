//! `restore_revisions` (#3894) on a kind whose own history goes back to a
//! revision. A sheet and a board are put back on ways of their own
//! (`command/agent_edits/restore.rs`).

use std::collections::HashMap;

use signex_engine::RevisionDropped;

use super::document_kinds;
use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::library::state::{EditorAddress, RowEditorView};

/// The revisions a kind's histories keep. Each answer is `None` for a key of
/// another kind and for a document not open, so one kind answers.
pub(crate) trait KeptRevisions: Sync {
    /// The revision the document last changed at in a way its undo steps do
    /// not show (#3931).
    fn changed_at(&self, docs: &DocumentState, key: &DocumentKey) -> Option<u64>;

    /// Put the document back to `revision` as one undo step; `Ok(false)`
    /// when it still is at it. `views` holds the rows' views.
    fn restore(
        &self,
        docs: &mut DocumentState,
        views: &mut HashMap<EditorAddress, RowEditorView>,
        key: &DocumentKey,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>>;

    /// [`Self::restore`] changed the document: bring its view and its dirty
    /// mark up to date where the restore itself does not.
    fn restored(&self, app: &mut Signex, key: &DocumentKey);
}

/// The kinds whose histories keep revisions.
pub(crate) fn kept_revisions() -> impl Iterator<Item = &'static dyn KeptRevisions> {
    (document_kinds().into_iter()).filter_map(|kind| kind.kept_revisions())
}
