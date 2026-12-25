//! A schematic sheet: held by its engine, which outlives a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::OpenDocumentKind;
use crate::app::document::DocumentKey;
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
}
