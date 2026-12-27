//! A schematic sheet: held by its engine, which outlives a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, RecoveryCopies};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::handlers::document_files::{begin_sheet_path_save, save_sheet_and_project};
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct SheetKind;

impl OpenDocumentKind for SheetKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Schematic(_)))
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Schematic)
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_schematic_save_asked(path.to_path_buf(), asked_by)
            .map(Some)
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        begin_sheet_path_save(app, path)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, None)
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.engines.keys().cloned().collect()
    }

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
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

    /// Nothing: the shared close parks or drops the engine, by the dirty mark.
    fn release_closing_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _tab: &TabKind,
        _park_dirty: bool,
    ) {
    }

    /// What was typed while the prompt was up goes with the edits.
    fn discard(&self, app: &mut Signex, _path: &Path) -> Task<Message> {
        app.drop_drafts_of_closed_sheets();
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&SheetKind)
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
        // Pending drafts belong to the sheet, not to the name it had.
        app.document_view.drafts.rekey(old, new);
        app.rekey_zone_drafts(old, new);
        app.rekey_note_drafts(old, new);
        // The channel the sheet shows goes with it (#2737).
        app.document_state.rekey_channel_view(old, new);
        app.rekey_timing_drafts(old, new);
        // So do a power rail rename waiting on its reads and a drawing value
        // still being typed: left at the old path, the rename would be refused
        // and the typed value would not be committed on the sheet (#3320).
        app.document_state.rekey_rail_renames(old, new);
        if let Some(live) = app.document_view.live_drawing_edit.as_mut()
            && live.path == old
        {
            live.path = new.to_path_buf();
        }
        // Before the engine moves: dropping it at the old path drops its preview.
        app.document_state.rekey_preview(old, new);
        if let Some(mut engine) = app.document_state.remove_engine(old) {
            // `Engine::save` writes to its own path; leaving the old one
            // would write the renamed sheet back under its old filename.
            engine.set_path(Some(new.to_path_buf()));
            app.document_state.insert_engine(new.to_path_buf(), engine);
        }
    }
}

impl RecoveryCopies for SheetKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.engines.keys().cloned().collect()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.engines.keys())
            .filter(|path| self.holds_edits(app, path))
            .cloned()
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.engines.contains_key(path) && app.document_state.is_document_dirty(path)
    }

    fn begin_copy(&self, app: &mut Signex, dir: &Path, path: &Path) -> Option<Task<Message>> {
        app.autosave_snapshot_task(dir, path)
    }
}
