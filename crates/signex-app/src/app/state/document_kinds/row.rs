//! A Component row: a draft of its library's table, addressed by library,
//! table and row, and never a file of its own.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, not_saved_automatically, not_saved_by_path};
use crate::app::handlers::document_files::save_sheet_and_project;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct RowKind;

impl OpenDocumentKind for RowKind {
    /// No file is a row: every list of files goes past it.
    fn holds(&self, _app: &Signex, _path: &Path) -> bool {
        false
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::ComponentEditor(_))
    }

    /// Refused: Save All writes the rows it is given by address, apart from
    /// the files.
    fn begin_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        Err(not_saved_automatically())
    }

    fn begin_path_save(&self, _app: &mut Signex, _path: &Path) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    /// The row is saved from its own Save; Ctrl+S here saves the project.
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

    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }
}
