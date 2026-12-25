//! The library drafts an extension opens from content and replaces (#4043),
//! as core operations of [`DocumentState`]: the unwritten mark, the
//! revision, and a whole-content replacement as one undo step checked
//! against the revision it was built from. The app side is
//! `crate::extension::writes`.

use std::path::Path;

use signex_library::{FootprintFile, SymbolFile};

use super::DocumentState;

impl DocumentState {
    /// The symbol or footprint draft at `path` holds content no file has
    /// yet: dirty, with no undo depth that reads clean. `false` when no
    /// library draft is open there.
    pub(crate) fn mark_library_draft_unwritten(&mut self, path: &Path) -> bool {
        if let Some(editor) = self.symbol_editors.get_mut(path) {
            editor.mark_dirty();
            return true;
        }
        if let Some(editor) = self.footprint_editors.get_mut(path) {
            editor.mark_dirty();
            return true;
        }
        false
    }

    /// The revision of the symbol or footprint draft at `path`.
    pub(crate) fn library_draft_revision(&self, path: &Path) -> Option<u64> {
        let symbol = self.symbol_editors.get(path).map(|e| e.draft.revision());
        symbol.or_else(|| self.footprint_editors.get(path).map(|e| e.draft.revision()))
    }

    /// Put `file` in the symbol draft at `path` as one undo step, when the
    /// draft still holds `expected_revision`; the new revision. The draft
    /// keeps its own file id. Every refusal names the path.
    pub(crate) fn replace_symbol_draft(
        &mut self,
        path: &Path,
        file: SymbolFile,
        expected_revision: u64,
    ) -> Result<u64, String> {
        let shown = path.display();
        let Some(editor) = self.symbol_editors.get_mut(path) else {
            return Err(format!("{shown}: no symbol document is open there"));
        };
        if editor.draft.is_read_only() {
            return Err(format!(
                "{shown}: the document is read-only until it is saved"
            ));
        }
        check_revision(path, editor.draft.revision(), expected_revision)?;
        if file.symbols.is_empty() {
            return Err(format!("{shown}: the content holds no symbol"));
        }
        editor.record_edit(None, |doc| {
            let live_id = doc.draft.file.file_uuid;
            doc.draft.file = file;
            doc.draft.file.file_uuid = live_id;
            doc.draft.active_idx = 0;
            doc.reset_view_for_symbol_switch();
            doc.mark_dirty();
            true
        });
        Ok(editor.draft.revision())
    }

    /// [`Self::replace_symbol_draft`] for the footprint draft at `path`.
    pub(crate) fn replace_footprint_draft(
        &mut self,
        path: &Path,
        file: FootprintFile,
        expected_revision: u64,
    ) -> Result<u64, String> {
        let shown = path.display();
        let Some(editor) = self.footprint_editors.get_mut(path) else {
            return Err(format!("{shown}: no footprint document is open there"));
        };
        check_revision(path, editor.draft.revision(), expected_revision)?;
        if file.footprints.is_empty() {
            return Err(format!("{shown}: the content holds no footprint"));
        }
        editor.record_edit(None, |doc| {
            let live_id = doc.draft.file.file_uuid;
            doc.draft.file = file;
            doc.draft.file.file_uuid = live_id;
            doc.draft.active_idx = 0;
            doc.switch_to_active();
            doc.mark_dirty();
            true
        });
        editor.gui.canvas_cache.clear();
        Ok(editor.draft.revision())
    }
}

/// `Err` naming `path` when the draft moved past `expected`.
fn check_revision(path: &Path, current: u64, expected: u64) -> Result<(), String> {
    if current == expected {
        return Ok(());
    }
    Err(format!(
        "{}: the document changed since revision {expected} (now {current}); nothing was replaced",
        path.display()
    ))
}
