//! The read for the dialog's list as work that starts once the project is of
//! one state (#4445). The dialog reads as computing while it waits. A run from
//! operands waits in `command/queries/whole_read.rs` instead, which answers
//! its caller.

use iced::Task;
use signex_engine::pcb::eco::EcoChangeList;
use signex_i18n::{I18n, RenderTranslatable as _, Translatable};

use super::headless::{UpdatePcbRead, UpdatePcbSlot};
use super::state::Phase;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex};

/// A read of the dialog; `list` is the one it replaces.
struct DialogRead {
    job: u64,
    list: Option<EcoChangeList>,
}

impl DialogRead {
    /// Whether the dialog that asked is open and has asked for no other read.
    fn is_wanted(&self, app: &Signex) -> bool {
        (app.ui_state.update_pcb.as_ref()).is_some_and(|dialog| dialog.job == self.job)
    }
}

/// Read for the dialog now, or once its project is of one state.
pub(super) fn start_dialog_read(app: &mut Signex, list: Option<EcoChangeList>) -> Task<Message> {
    let docs = &app.document_state;
    let Some(dialog) = app.ui_state.update_pcb.as_mut() else {
        return Task::none();
    };
    let Some(project) = docs.project_by_id(dialog.core.project) else {
        super::update::fail_project_closed(app, UpdatePcbSlot::Dialog);
        return Task::none();
    };
    let board = dialog.core.board.as_deref();
    if board.and_then(|board| docs.board_engine(board)).is_none() {
        return Task::none();
    }
    let read = WholeRead::of_project(project, ProjectReads::SheetsAndBoards);
    let job = app.agent.next_update_pcb_job();
    dialog.core.job = job;
    dialog.core.phase = Phase::Computing;
    dialog.validation = None;
    app.start_settled(read, Box::new(DialogRead { job, list }))
}

/// The dialog's read landed. `Some`: what it read no longer counts, so it
/// starts again and its result is dropped.
pub(super) fn read_again(app: &mut Signex) -> Option<Task<Message>> {
    let dialog = app.ui_state.update_pcb.as_mut()?;
    let hold = dialog.holds.read_again(&app.document_state)?;
    let again = DialogRead {
        job: dialog.core.job,
        list: dialog.core.list.clone(),
    };
    Some(app.start_again_settled(hold, Box::new(again)))
}

/// Why the list of `slot` may not change documents any more, in `i18n`. A run
/// from operands reads again instead, before it comes to this.
pub(super) fn change_refusal(app: &Signex, slot: UpdatePcbSlot, i18n: &I18n) -> Option<String> {
    if slot == UpdatePcbSlot::Run {
        return None;
    }
    let holds = &app.ui_state.update_pcb.as_ref()?.holds;
    let why = holds.change_refusal(&app.document_state)?;
    Some(why.localized(i18n).into_string())
}

impl SettledWork for DialogRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if !self.is_wanted(app) {
            return Task::none();
        }
        let slot = UpdatePcbSlot::Dialog;
        let Some(dialog) = app.ui_state.update_pcb.as_mut() else {
            return Task::none();
        };
        dialog.holds.begin(hold);
        let project = dialog.core.project;
        let board = dialog.core.board.clone();
        // Both can have been closed while this waited, and the project opened
        // again as another one.
        if app.document_state.project_by_id(project).is_none() {
            super::update::fail_project_closed(app, slot);
            return Task::none();
        }
        if let Some(board) = board
            && app.document_state.board_engine(&board).is_none()
        {
            app.fail_update_pcb_board_missing(slot, &board);
            return Task::none();
        }
        let list = self.list;
        super::update::read_design(app, UpdatePcbRead { slot, list })
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.is_wanted(app) {
            let shown = why.localized(&app.ui_state.i18n).into_string();
            app.fail_update_pcb_as(UpdatePcbSlot::Dialog, &why.render_en_us(), shown);
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}
