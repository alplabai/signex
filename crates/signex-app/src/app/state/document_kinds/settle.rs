//! Settling: what a mode or a typed draft holds apart from its document goes
//! into it before a save, a close, a quit or a branch switch reads what is
//! unsaved. One document settles through its kind
//! ([`OpenDocumentKind::settle`](super::OpenDocumentKind::settle)); every
//! open one, or a project's, through [`settle_open_documents`].

use crate::app::Signex;
use crate::app::state::ProjectId;

/// Why one document is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettleFor {
    /// Ctrl+S or `save_document` writes it next.
    Save,
    /// Its tab closes and its unsaved work is parked. With `keep_session`
    /// the person did not close it, and their typed drafts stay pending.
    Close { keep_session: bool },
}

/// Whose open documents are settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettleScope {
    All,
    Project(ProjectId),
}

/// Land the typed drafts in `scope`, then the board sketch. `false`: the bake
/// refused, the sketch is kept, the notice says why and the caller holds.
pub(crate) fn settle_open_documents(app: &mut Signex, scope: SettleScope) -> bool {
    match scope {
        SettleScope::All => app.commit_pending_title_block_drafts(),
        SettleScope::Project(id) => app.commit_drafts_of_project(id),
    }
    settle_open_sketch(app, scope)
}

/// [`settle_open_documents`] for a caller that leaves the typed drafts be.
pub(crate) fn settle_open_sketch(app: &mut Signex, scope: SettleScope) -> bool {
    let Some(board) = app.board_sketch_owed() else {
        return true;
    };
    let in_scope = match scope {
        SettleScope::All => true,
        SettleScope::Project(id) => (app.document_state)
            .document_project(&board)
            .is_some_and(|project| project.id == id),
    };
    !in_scope || app.settle_board_sketch_of(Some(&board))
}
