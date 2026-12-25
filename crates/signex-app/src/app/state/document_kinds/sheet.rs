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
