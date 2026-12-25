//! A PCB: held by its tab's board engine, or parked once a dirty tab closed.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, not_saved_by_path};
use crate::app::document::DocumentKey;
use crate::app::handlers::document_files::save_sheet_and_project;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct BoardKind;

impl OpenDocumentKind for BoardKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Pcb(_)))
    }

    /// The Layer Stack, Polygon Manager and Length Matching tabs are pages
    /// of their board.
    fn shows(&self, tab: &TabKind) -> bool {
        matches!(
            tab,
            TabKind::Pcb | TabKind::LayerStack | TabKind::PolygonManager | TabKind::LengthMatching
        )
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_pcb_save_asked(path.to_path_buf(), asked_by)
    }

    /// Refused: a board is saved from its tab or by Save All.
    fn begin_path_save(&self, _app: &mut Signex, _path: &Path) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, Some(path.to_path_buf()))
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    /// Not guarded: two spellings of one board are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }
}
