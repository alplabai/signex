//! The two library drafts, a symbol and a footprint: held by their editors,
//! which outlive a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::OpenDocumentKind;
use crate::app::document::DocumentKey;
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
        refuse_tab_save(app, path)?;
        let symbol = tab.as_symbol_editor().map_or(path, PathBuf::as_path);
        Ok(app.save_primitive_document(symbol.to_path_buf()))
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.symbol_editors.keys().cloned().collect()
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
        refuse_tab_save(app, path)?;
        let footprint = tab.as_footprint_editor().map_or(path, PathBuf::as_path);
        Ok(app.save_primitive_document(footprint.to_path_buf()))
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.footprint_editors.keys().cloned().collect()
    }
}
