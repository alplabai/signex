//! Generate as work that starts once the board's project is of one state
//! (#4445). The dialog counts as writing meanwhile, so nothing in it changes
//! what is written, and Stop then ends the run before it reads anything.

use std::borrow::Cow;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use super::stop::StopFlag;
use super::write::GenerateInto;
use super::{FabOutputsState, FabProblem};
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::io_ports::FolderPick;

/// The dialog's Generate.
pub(super) struct GenerateFiles {
    /// The dialog as it was when Generate was pressed.
    pub(super) dialog: FabOutputsState,
    pub(super) folder: FolderPick,
    pub(super) generation: u64,
    pub(super) stop: StopFlag,
}

impl GenerateFiles {
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let reads = ProjectReads::SheetsAndBoards;
        let read = app.document_state.whole_read_of(&self.dialog.board, reads);
        app.start_settled(read, Box::new(self))
    }
}

impl SettledWork for GenerateFiles {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        let Self {
            dialog,
            folder,
            generation,
            stop,
        } = *self;
        if stop.is_set() {
            app.fab_outputs_written(generation, Err(FabProblem::Stopped));
            return Task::none();
        }
        // The copy the files are written from: designators as the project's
        // standard shows them (#1416).
        let shown = app.document_state.pcb_board_shown(&dialog.board);
        let Some(board) = shown.map(Cow::into_owned) else {
            app.fab_outputs_written(generation, Err(FabProblem::BoardGone));
            return Task::none();
        };
        let job = app.generate_job(&dialog, app.fab_output_kinds(&dialog), board);
        let into = GenerateInto {
            listing: app.admit_picked_folder_listing(&folder),
            target: app.admit_picked_folder(folder),
        };
        super::update::run_watched(job, into, generation, stop)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        let problem = FabProblem::NotOneState(why.render_en_us());
        app.fab_outputs_written(self.generation, Err(problem));
        Task::none()
    }
}
