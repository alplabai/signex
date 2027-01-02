//! The read of the comparison as work that starts once the project is of one
//! state (#4445). The dialog reads as computing while it waits.
//! `apply_board_schematic_differences` goes through
//! `command/queries/whole_read.rs` instead, which refuses it and does not
//! wait.

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::ProjectId;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::update_pcb::Phase;
use crate::app::{Message, Signex};

/// A read of the dialog.
struct DialogRead {
    project: ProjectId,
    job: u64,
}

impl DialogRead {
    /// Whether the dialog that asked is open and has asked for no other read.
    fn is_wanted(&self, app: &Signex) -> bool {
        (app.ui_state.compare_board.as_ref())
            .is_some_and(|dialog| dialog.project == self.project && dialog.job == self.job)
    }
}

/// Read for the dialog now, or once its project is of one state.
pub(super) fn start_dialog_read(app: &mut Signex) -> Task<Message> {
    let Some(dialog) = app.ui_state.compare_board.as_mut() else {
        return Task::none();
    };
    let docs = &app.document_state;
    let project = docs.project_by_id(dialog.project);
    let has_board = docs.board_engine(&dialog.board).is_some();
    let Some(project) = project.filter(|_| has_board) else {
        // The read says what is missing.
        return super::update::read_design(app);
    };
    let read = WholeRead::of_project(project, ProjectReads::SheetsAndBoards);
    let work = DialogRead {
        project: dialog.project,
        job: dialog.next_job(),
    };
    dialog.phase = Phase::Computing;
    dialog.error = None;
    dialog.confirming = false;
    // A check of the old report can no longer land (its job is stale).
    dialog.checking = false;
    dialog.pending = None;
    app.start_settled(read, Box::new(work))
}

/// The dialog's read landed. `Some`: what it read no longer counts, so it
/// starts again and its result is dropped.
pub(super) fn read_again(app: &mut Signex) -> Option<Task<Message>> {
    let dialog = app.ui_state.compare_board.as_mut()?;
    let hold = dialog.holds.read_again(&app.document_state)?;
    let again = DialogRead {
        project: dialog.project,
        job: dialog.job,
    };
    Some(app.start_again_settled(hold, Box::new(again)))
}

/// Why the report shown may not change documents any more.
pub(super) fn change_refusal(app: &Signex) -> Option<String> {
    let holds = &app.ui_state.compare_board.as_ref()?.holds;
    let why = holds.change_refusal(&app.document_state)?;
    Some(why.localized(&app.ui_state.i18n).into_string())
}

impl SettledWork for DialogRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if !self.is_wanted(app) {
            return Task::none();
        }
        if let Some(dialog) = app.ui_state.compare_board.as_mut() {
            dialog.holds.begin(hold);
        }
        super::update::read_design(app)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.is_wanted(app) {
            let shown = why.localized(&app.ui_state.i18n).into_string();
            app.fail_compare_board(shown);
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}
