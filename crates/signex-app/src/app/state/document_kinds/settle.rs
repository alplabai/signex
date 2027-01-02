//! Settling: what a mode or a typed draft holds apart from its document goes
//! into it before a save, a close, a quit or a branch switch reads what is
//! unsaved. One document settles through its kind
//! ([`OpenDocumentKind::settle`](super::OpenDocumentKind::settle)); every
//! open one, or a project's, through [`settle_open_documents`].

use std::path::Path;

use super::document_kinds;
use crate::app::Signex;
use crate::app::state::{DocumentState, ProjectId};

/// Why one document is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettleFor {
    /// Ctrl+S or `save_document` writes it next.
    Save,
    /// Its tab closes and its unsaved work is parked. With `keep_session`
    /// the person did not close it, and their typed drafts stay pending.
    Close { keep_session: bool },
}

impl SettleFor {
    /// Whether the values typed for a sheet land on it: only with the
    /// person's own close.
    pub(super) fn lands_typed_values(self) -> bool {
        matches!(
            self,
            Self::Close {
                keep_session: false
            }
        )
    }
}

/// Whose open documents are settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettleScope {
    All,
    /// Those that may close with the project
    /// ([`DocumentState::may_close_with`], for a sheet
    /// `sheet_may_close_with`), before it is closed for good or to be opened
    /// again.
    Project(ProjectId),
}

impl SettleScope {
    /// Is the document at `path` one of them?
    pub(super) fn covers(self, docs: &DocumentState, path: &Path) -> bool {
        match self {
            Self::All => true,
            Self::Project(id) => docs.may_close_with(path, id),
        }
    }
}

/// Land the typed drafts in `scope`, then what a mode holds. `false`: a mode
/// refused and keeps it, the notice says why and the caller holds.
pub(crate) fn settle_open_documents(app: &mut Signex, scope: SettleScope) -> bool {
    settle_typed_drafts(app, scope);
    settle_open_modes(app, scope)
}

/// [`settle_open_documents`] for a caller that leaves a mode be: only the
/// typed drafts.
pub(crate) fn settle_typed_drafts(app: &mut Signex, scope: SettleScope) {
    for kind in document_kinds() {
        kind.settle_drafts(app, scope);
    }
}

/// [`settle_open_documents`] for a caller that leaves the typed drafts be.
pub(crate) fn settle_open_modes(app: &mut Signex, scope: SettleScope) -> bool {
    (document_kinds().into_iter()).all(|kind| kind.settle_mode(app, scope))
}
