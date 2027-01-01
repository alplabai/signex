//! Generate as work that starts once the board's project is of one state
//! (#4445). The dialog counts as writing meanwhile, so nothing in it changes
//! what is written. A Stop meanwhile ends the run at its next step. The
//! closed sheets the assembly drawings need are read before the files are
//! made, and the files are made only while the project is still of the state
//! they were read in.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};
use uuid::Uuid;

use super::stop::StopFlag;
use super::write::GenerateInto;
use super::{FabOutputKinds, FabOutputsState, FabProblem};
use crate::app::board_output::{BOTH_SIDES, MarksRead, PrintedMarks, printed_marks, read_marks};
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

/// The footprints the assembly drawings among `kinds` mark not fitted; none
/// are asked for without one.
pub(super) fn drawn_marks(app: &Signex, board: &Path, kinds: &FabOutputKinds) -> PrintedMarks {
    if kinds.assembly_pdf || kinds.assembly_svg {
        printed_marks(app, board, &BOTH_SIDES)
    } else {
        PrintedMarks::Known(HashSet::new())
    }
}

impl GenerateFiles {
    fn land(self: Box<Self>, app: &mut Signex, hold: ReadHold, marks: MarksRead) -> Task<Message> {
        if self.stop.is_set() {
            return ended(app, self.generation, FabProblem::Stopped);
        }
        if !hold.holds(&app.document_state) {
            return app.start_again_settled(hold, self);
        }
        match marks {
            Ok(marks) => self.write(app, marks),
            Err(why) => ended(app, self.generation, FabProblem::AssemblyRefused(why)),
        }
    }

    fn write(self: Box<Self>, app: &mut Signex, marks: HashSet<Uuid>) -> Task<Message> {
        let Self {
            dialog,
            folder,
            generation,
            stop,
        } = *self;
        // The copy the files are written from: designators as the project's
        // standard shows them (#1416).
        let shown = app.document_state.pcb_board_shown(&dialog.board);
        let Some(board) = shown.map(Cow::into_owned) else {
            return ended(app, generation, FabProblem::BoardGone);
        };
        let kinds = app.fab_output_kinds(&dialog);
        let job = app.generate_job(&dialog, kinds, (board, marks));
        let into = GenerateInto {
            listing: app.admit_picked_folder_listing(&folder),
            target: app.admit_picked_folder(folder),
        };
        super::update::run_watched(job, into, generation, stop)
    }
}

impl SettledWork for GenerateFiles {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let kinds = app.fab_output_kinds(&self.dialog);
        match drawn_marks(app, &self.dialog.board, &kinds) {
            PrintedMarks::Known(marks) => self.land(app, hold, Ok(marks)),
            PrintedMarks::Closed(closed) => {
                read_marks(app, *closed, move |app, marks| self.land(app, hold, marks))
            }
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        let problem = if self.stop.is_set() {
            FabProblem::Stopped
        } else {
            FabProblem::NotOneState(why.render_en_us())
        };
        ended(app, self.generation, problem)
    }
}

/// The run `generation` wrote nothing, for `problem`.
fn ended(app: &mut Signex, generation: u64, problem: FabProblem) -> Task<Message> {
    app.fab_outputs_written(generation, Err(problem));
    Task::none()
}
