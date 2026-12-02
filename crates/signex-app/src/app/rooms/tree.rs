//! A click on a room row of the Projects tree (#3305, mockup row 163).

use std::path::Path;

use iced::Task;
use pcb_geom::ItemRef;
use uuid::Uuid;

use crate::app::{Message, Signex};

impl Signex {
    /// Select `room` on the board of the project at `project_idx` and bring
    /// that board's tab to the front. A closed board is opened and the room
    /// is selected when its read lands (#3381).
    pub(crate) fn select_room_from_tree(
        &mut self,
        project_idx: usize,
        room: Uuid,
    ) -> Task<Message> {
        // The latest click wins over one still waiting on a read.
        self.ui_state.rooms.tree_select = None;
        let docs = &self.document_state;
        let Some(project) = docs.projects.get(project_idx) else {
            return Task::none();
        };
        let Some(pcb) = project.data.pcb_file.as_deref() else {
            return Task::none();
        };
        let board = project.dir().join(pcb);
        if self.select_room_on_board(&board, room) {
            return Task::none();
        }
        let task = self
            .open_path_reported(board.clone())
            .unwrap_or_else(|_| Task::none());
        // A parked board gets its tab at once; a read selects when it lands.
        if !self.select_room_on_board(&board, room) {
            self.ui_state.rooms.tree_select = Some((board, room));
        }
        task
    }

    /// A read of the board at `opened` finished: a room row clicked while
    /// it was closed is selected now. A failed read drops the request.
    pub(crate) fn resume_tree_room(&mut self, opened: &Path) {
        let waiting = self.ui_state.rooms.tree_select.as_ref();
        if waiting.is_none_or(|(board, _)| board != opened) {
            return;
        }
        if let Some((board, room)) = self.ui_state.rooms.tree_select.take() {
            self.select_room_on_board(&board, room);
        }
    }

    /// Bring the tab holding the board at `board` to the front and select
    /// `room` on it; false when no tab holds that board.
    fn select_room_on_board(&mut self, board: &Path, room: Uuid) -> bool {
        let docs = &self.document_state;
        // A Layer Stack tab shares the board's path but holds no board.
        let tab = (0..docs.tabs.len())
            .find(|&i| docs.tabs[i].path == board && docs.tab_board_engine(i).is_some());
        let Some(tab) = tab else {
            return false;
        };
        if tab != self.document_state.active_tab {
            self.park_active_schematic_session();
            self.document_state.active_tab = tab;
            self.sync_active_tab();
        }
        self.select_pcb_items(&[ItemRef::Room(room)]);
        true
    }
}
