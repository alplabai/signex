//! The two library drafts, a symbol and a footprint: held by their editors,
//! which outlive a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, RecoveryCopies};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::handlers::document_files::refuse_tab_save;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct SymbolKind;

pub(super) struct FootprintKind;

impl OpenDocumentKind for SymbolKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Symbol(_)))
    }

    /// The Pin table tab is a page of its symbol.
    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::SymbolEditor(_) | TabKind::PinTable)
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.save_primitive_tab_at(path).map(Some)
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        app.save_primitive_tab_at(path)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        begin_draft_tab_save(app, path, tab.as_symbol_editor())
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.symbol_editors.keys().cloned().collect()
    }

    fn unsaved_drafts(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.dirty_primitive_paths()
            .filter(|path| docs.symbol_editors.contains_key(path))
            .collect()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
    }

    fn close_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _park_dirty: bool,
        _keep_session: bool,
    ) -> Option<Task<Message>> {
        None
    }

    /// The Pin table goes with its symbol's tab.
    fn release_closing_tab(&self, app: &mut Signex, _idx: usize, tab: &TabKind, park_dirty: bool) {
        let Some(symbol) = tab.as_symbol_editor() else {
            return;
        };
        release_editor(app, symbol, park_dirty);
        app.drop_pin_table_tab_of(symbol);
    }

    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.keep_owed_cascade(path);
        app.document_state.symbol_editors.remove(path);
        close_draft_tab(app, path, |tab| matches!(tab, TabKind::SymbolEditor(_)))
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&SymbolKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_symbol_editor(old, new);
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::SymbolEditor(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }
}

impl RecoveryCopies for SymbolKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.symbol_editors.keys().cloned().collect()
    }

    /// Not a draft whose save is in flight: its bytes are being written.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.symbol_editors.iter())
            .filter(|(_, editor)| editor.is_dirty())
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.symbol_editors.contains_key(path) && app.is_dirty_primitive_editor(path)
    }

    fn begin_copy(&self, app: &mut Signex, dir: &Path, path: &Path) -> Option<Task<Message>> {
        app.autosave_primitive_snapshot_task(dir, path)
    }
}

impl OpenDocumentKind for FootprintKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Footprint(_)))
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::FootprintEditor(_))
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.save_primitive_tab_at(path).map(Some)
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        app.save_primitive_tab_at(path)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        begin_draft_tab_save(app, path, tab.as_footprint_editor())
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.footprint_editors.keys().cloned().collect()
    }

    fn unsaved_drafts(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.dirty_primitive_paths()
            .filter(|path| docs.footprint_editors.contains_key(path))
            .collect()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
    }

    fn close_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _park_dirty: bool,
        _keep_session: bool,
    ) -> Option<Task<Message>> {
        None
    }

    fn release_closing_tab(&self, app: &mut Signex, _idx: usize, tab: &TabKind, park_dirty: bool) {
        if let Some(footprint) = tab.as_footprint_editor() {
            release_editor(app, footprint, park_dirty);
        }
    }

    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.keep_owed_cascade(path);
        app.document_state.footprint_editors.remove(path);
        close_draft_tab(app, path, |tab| matches!(tab, TabKind::FootprintEditor(_)))
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&FootprintKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_footprint_editor(old, new);
        app.rekey_footprint_dxf(old, new);
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::FootprintEditor(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }
}

impl DocumentState {
    /// Move the symbol editor at `from` to `to`. Was there one?
    pub(crate) fn rekey_symbol_editor(&mut self, from: &Path, to: &Path) -> bool {
        let Some(mut editor) = self.symbol_editors.remove(from) else {
            return false;
        };
        editor.path = to.to_path_buf();
        self.symbol_editors.insert(to.to_path_buf(), editor);
        true
    }

    /// Move the footprint editor at `from` to `to`. Was there one?
    pub(crate) fn rekey_footprint_editor(&mut self, from: &Path, to: &Path) -> bool {
        let Some(mut editor) = self.footprint_editors.remove(from) else {
            return false;
        };
        editor.path = to.to_path_buf();
        self.footprint_editors.insert(to.to_path_buf(), editor);
        true
    }
}

impl RecoveryCopies for FootprintKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.footprint_editors.keys())
            .cloned()
            .collect()
    }

    /// Not a draft whose save is in flight: its bytes are being written.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.footprint_editors.iter())
            .filter(|(_, editor)| editor.is_dirty())
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.footprint_editors.contains_key(path)
            && app.is_dirty_primitive_editor(path)
    }

    fn begin_copy(&self, app: &mut Signex, dir: &Path, path: &Path) -> Option<Task<Message>> {
        app.autosave_primitive_snapshot_task(dir, path)
    }
}

/// Ctrl+S on the tab at `tab_path`: save the draft at `editor`, or at the
/// tab's own path when the tab is a page of it (the Pin table).
fn begin_draft_tab_save(
    app: &mut Signex,
    tab_path: &Path,
    editor: Option<&PathBuf>,
) -> anyhow::Result<Task<Message>> {
    refuse_tab_save(app, tab_path)?;
    let path = editor.map_or(tab_path, PathBuf::as_path).to_path_buf();
    Ok(app.save_primitive_document(path))
}

/// Drop the editor of the closing tab at `path`, unless the user asked to
/// close a dirty one: that draft is parked with its dirty marker, so Save
/// All can still write it. A dropped draft takes its marker with it: a stale
/// mark with no editor behind it would make quit's Save All fail on a file
/// nobody can save.
fn release_editor(app: &mut Signex, path: &Path, park_dirty: bool) {
    if park_dirty && app.document_state.is_document_dirty(path) {
        return;
    }
    app.keep_owed_cascade(path);
    app.document_state.symbol_editors.remove(path);
    let pending = &mut app.library.pending_symbol_delete;
    if pending.as_ref().is_some_and(|delete| delete.path == path) {
        *pending = None;
    }
    app.document_state.footprint_editors.remove(path);
    app.document_state.mark_document_clean(path);
}

/// Close the tab at `path` that `is_editor` accepts, so a discarded draft
/// cannot linger as a clean-looking editor that a later edit would re-dirty
/// and Ctrl+S would write. Such a tab can have `project_id: None` (a library
/// nested under the project), so the project-close sweep by `project_id`
/// would never reach it.
fn close_draft_tab(
    app: &mut Signex,
    path: &Path,
    is_editor: fn(&TabKind) -> bool,
) -> Task<Message> {
    let tab =
        (app.document_state.tabs.iter()).position(|tab| tab.path == path && is_editor(&tab.kind));
    match tab {
        Some(idx) => app.close_tab_now(idx),
        None => Task::none(),
    }
}
