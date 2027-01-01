//! What the editors of a symbol and a footprint keep of their files: the
//! save point and the unsaved flag, and the revisions their steps go back to.

use std::collections::HashMap;
use std::path::Path;

use signex_engine::RevisionDropped;

use super::primitives::{FootprintKind, SymbolKind};
use super::{KeptRevisions, SavedMarks};
use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::library::state::{EditorAddress, RowEditorView};

/// The editor keeps the save point and sets its flag at every step itself.
impl SavedMarks for SymbolKind {
    fn is_at_save_point(&self, _docs: &DocumentState, _path: &Path) -> Option<bool> {
        None
    }

    fn mark_saved(&self, docs: &mut DocumentState, path: &Path) {
        if let Some(editor) = docs.symbol_editors.get_mut(path) {
            editor.mark_saved();
        }
    }

    fn clear_marks(&self, docs: &mut DocumentState, path: &Path) {
        if let Some(editor) = docs.symbol_editors.get_mut(path) {
            editor.set_dirty(false);
        }
    }
}

/// As a symbol's.
impl SavedMarks for FootprintKind {
    fn is_at_save_point(&self, _docs: &DocumentState, _path: &Path) -> Option<bool> {
        None
    }

    fn mark_saved(&self, docs: &mut DocumentState, path: &Path) {
        if let Some(editor) = docs.footprint_editors.get_mut(path) {
            editor.mark_saved();
        }
    }

    fn clear_marks(&self, docs: &mut DocumentState, path: &Path) {
        if let Some(editor) = docs.footprint_editors.get_mut(path) {
            editor.set_dirty(false);
        }
    }
}

/// Every change and every opening of a draft moves its revision.
impl KeptRevisions for SymbolKind {
    fn changed_at(&self, docs: &DocumentState, key: &DocumentKey) -> Option<u64> {
        let DocumentKey::Symbol(path) = key else {
            return None;
        };
        (docs.symbol_editors.get(path)).map(|editor| editor.draft.revision())
    }

    fn restore(
        &self,
        docs: &mut DocumentState,
        _views: &mut HashMap<EditorAddress, RowEditorView>,
        key: &DocumentKey,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>> {
        let DocumentKey::Symbol(path) = key else {
            return None;
        };
        Some((docs.symbol_editors.get_mut(path)?).restore_revision(revision))
    }

    fn restored(&self, _app: &mut Signex, _key: &DocumentKey) {}
}

/// As a symbol's.
impl KeptRevisions for FootprintKind {
    fn changed_at(&self, docs: &DocumentState, key: &DocumentKey) -> Option<u64> {
        let DocumentKey::Footprint(path) = key else {
            return None;
        };
        (docs.footprint_editors.get(path)).map(|editor| editor.draft.revision())
    }

    fn restore(
        &self,
        docs: &mut DocumentState,
        _views: &mut HashMap<EditorAddress, RowEditorView>,
        key: &DocumentKey,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>> {
        let DocumentKey::Footprint(path) = key else {
            return None;
        };
        Some((docs.footprint_editors.get_mut(path)?).restore_revision(revision))
    }

    fn restored(&self, _app: &mut Signex, _key: &DocumentKey) {}
}
