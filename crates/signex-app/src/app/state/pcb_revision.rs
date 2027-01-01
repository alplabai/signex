//! Board revisions that tell a PCB save completion whether its bytes are
//! still the board (#1040).
//!
//! The counter is global and never reused, and an engine's own edits raise it
//! too (`note_pcb_revision`): a tab closed mid-write and the same
//! file reopened gets a fresh stamp, so the old write cannot mark the new tab
//! clean. The map is keyed by path and survives a tab close for that reason.

use std::path::Path;

use super::DocumentState;
use signex_engine::pcb::BoardEngine;
use signex_types::pcb::PcbBoard;

impl DocumentState {
    /// Stamp `path` with a fresh, never-reused revision (the first is 1).
    pub(crate) fn stamp_pcb_revision(&mut self, path: &Path) -> u64 {
        self.next_pcb_revision += 1;
        self.pcb_revisions
            .insert(path.to_path_buf(), self.next_pcb_revision);
        self.next_pcb_revision
    }

    /// Note that `path`'s engine reached `revision`: the map keeps it past
    /// a tab close, and no later engine for any path starts at or below it.
    pub(super) fn note_pcb_revision(&mut self, path: &Path, revision: u64) {
        self.pcb_revisions.insert(path.to_path_buf(), revision);
        self.next_pcb_revision = self.next_pcb_revision.max(revision);
    }

    /// A PCB's save revision is keyed by path (#1040): when its file moves,
    /// `to` takes a fresh revision, and so does the engine now held there,
    /// as a step that changes no content (#4485). Carrying `from`'s revision
    /// along could lower `to`'s, so that a check owed at that value on a
    /// board once at `to` would read as current. Call it after the engine
    /// moved. `from`'s revision before the move and the fresh one, when
    /// `from` had one: a check owed at the first follows its board.
    pub(super) fn rekey_pcb_revision(&mut self, from: &Path, to: &Path) -> Option<(u64, u64)> {
        let before = self.pcb_revisions.remove(from);
        if before.is_none() && !self.pcb_revisions.contains_key(to) {
            return None;
        }
        // Above the engine's own revision too: a glyph refresh moves it
        // without noting it here.
        let held = self.moved_engine(to).map(|engine| engine.revision());
        self.next_pcb_revision = self.next_pcb_revision.max(held.unwrap_or(0));
        let fresh = self.stamp_pcb_revision(to);
        if let Some(engine) = self.moved_engine(to) {
            engine.raise_revision_to(fresh);
        }
        before.map(|before| (before, fresh))
    }

    /// The engine held at `path`, open or parked.
    fn moved_engine(&mut self, path: &Path) -> Option<&mut BoardEngine> {
        match self.boards.get_mut(path) {
            Some(engine) => Some(engine),
            None => self.parked_pcb_boards.get_mut(path),
        }
    }

    /// A board engine for `path` read from disk (or equal to it), starting
    /// above every revision the path reached before.
    pub(crate) fn new_board_engine(&mut self, path: &Path, board: PcbBoard) -> BoardEngine {
        BoardEngine::new(board, self.stamp_pcb_revision(path))
    }

    /// The one write path for a tab's whole board after it opened: a new
    /// engine with an empty history, equal to the file.
    pub(crate) fn set_pcb_board(&mut self, tab_idx: usize, board: PcbBoard) {
        self.replace_pcb_engine(tab_idx, |revision| Some(BoardEngine::new(board, revision)));
    }

    /// [`Self::set_pcb_board`] for a board that is not known to equal the
    /// file (a recovery copy): dirty until the next save.
    pub(crate) fn set_unsaved_pcb_board(&mut self, tab_idx: usize, board: PcbBoard) {
        self.replace_pcb_engine(tab_idx, |revision| {
            Some(BoardEngine::unsaved(board, revision))
        });
    }

    /// Drop a tab's cached board (a failed History restore); that is a change
    /// a save in flight must not mark clean either.
    pub(crate) fn drop_pcb_board(&mut self, tab_idx: usize) {
        self.replace_pcb_engine(tab_idx, |_| None);
    }

    fn replace_pcb_engine(
        &mut self,
        tab_idx: usize,
        make: impl FnOnce(u64) -> Option<BoardEngine>,
    ) {
        let Some(path) = self.tabs.get(tab_idx).map(|tab| tab.path.clone()) else {
            return;
        };
        let revision = self.stamp_pcb_revision(&path);
        self.set_tab_board_engine(tab_idx, make(revision));
        // A restore or a dropped board replaced the content (ADR-0008 D7).
        self.note_document_changed(&path);
    }
}
