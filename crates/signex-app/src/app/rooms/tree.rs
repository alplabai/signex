//! A click on a room row of the Projects tree (#3305, mockup row 163).

use iced::Task;
use pcb_geom::ItemRef;
use uuid::Uuid;

use crate::app::{Message, Signex};

impl Signex {
    /// Select `room` on the board of the project at `project_idx` and bring
    /// that board's tab to the front. A board with no tab is opened and the
    /// click selects nothing: the tree lists a board's rooms only while it
    /// is loaded, so that is a board closed since.
    pub(crate) fn select_room_from_tree(
        &mut self,
        project_idx: usize,
        room: Uuid,
    ) -> Task<Message> {
        let docs = &self.document_state;
        let Some(project) = docs.projects.get(project_idx) else {
            return Task::none();
        };
        let Some(pcb) = project.data.pcb_file.as_deref() else {
            return Task::none();
        };
        let board = project.dir().join(pcb);
        // A Layer Stack tab shares the board's path but holds no board.
        let tab = (0..docs.tabs.len())
            .find(|&i| docs.tabs[i].path == board && docs.tab_board_engine(i).is_some());
        let Some(tab) = tab else {
            return self
                .open_path_reported(board)
                .unwrap_or_else(|_| Task::none());
        };
        if tab != self.document_state.active_tab {
            self.park_active_schematic_session();
            self.document_state.active_tab = tab;
            self.sync_active_tab();
        }
        self.select_pcb_items(&[ItemRef::Room(room)]);
        Task::none()
    }
}
