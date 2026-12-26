//! A PCB: held by its tab's board engine, or parked once a dirty tab closed.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, RecoveryCopies, not_saved_by_path};
use crate::app::document::{DocumentKey, UnsavedDocuments};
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

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    /// A sketch with changes its board has not taken yet is that board's
    /// unsaved work too (#2234).
    fn unsaved_elsewhere(&self, app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments {
            files: app.board_sketch_owed().into_iter().collect(),
            rows: Vec::new(),
        }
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

    /// The board's pages go with its own tab.
    fn release_closing_tab(&self, app: &mut Signex, idx: usize, tab: &TabKind, park_dirty: bool) {
        if !matches!(tab, TabKind::Pcb) {
            return;
        }
        let Some(board) = (app.document_state.tabs.get(idx)).map(|tab| tab.path.clone()) else {
            return;
        };
        app.drop_board_pages_of(&board);
        app.park_or_drop_closing_pcb(idx, park_dirty);
    }

    /// Nothing: a parked board went with its dirty mark, and an open one
    /// stays until its project closes its tab.
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&BoardKind)
    }

    /// A board already held at `new`: moving this one there would part it
    /// from its tab or lose one of the two, so nothing moves and the board
    /// stays whole at its old path (#2971).
    fn rekey_refusal(&self, docs: &DocumentState, old: &Path, new: &Path) -> Option<&'static str> {
        (docs.pcb_path_clash(old, new)).then_some("a board is already open there")
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_pcb_revision(old, new);
        app.document_state.rekey_open_pcb_board(old, new);
        app.document_state.rekey_parked_pcb_board(old, new);
        app.rekey_board_sketch(old, new);
        app.rekey_board_3d(old, new);
        app.rekey_only_unrouted(old, new);
        // A DRC check an answer waits for follows its board (#4114).
        app.rekey_copper_checks(old, new);
    }
}

impl RecoveryCopies for BoardKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.open_pcb_paths()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.dirty_pcb_paths()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.is_dirty_pcb(path)
    }

    fn begin_copy(&self, app: &mut Signex, dir: &Path, path: &Path) -> Option<Task<Message>> {
        app.autosave_pcb_snapshot_task(dir, path)
    }
}
