//! The read for the dialog's list as work that starts once the project is of
//! one state (#4445). The dialog reads as computing while it waits.
//! `back_annotate_schematics` waits in `command/queries/whole_read.rs`
//! instead, which answers its caller.

use iced::Task;
use signex_engine::pcb::eco::BackChangeList;
use signex_i18n::{RenderTranslatable as _, Translatable};

use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::ProjectId;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::update_pcb::Phase;
use crate::app::{Message, Signex};

/// A read of the dialog; `list` is the one it replaces.
struct DialogRead {
    project: ProjectId,
    job: u64,
    list: Option<BackChangeList>,
}

impl DialogRead {
    /// Whether the dialog that asked is open and has asked for no other read.
    fn is_wanted(&self, app: &Signex) -> bool {
        (app.ui_state.back_annotate.as_ref())
            .is_some_and(|dialog| dialog.project == self.project && dialog.job == self.job)
    }
}

impl Signex {
    /// Read the design and diff it against the board once the project is of
    /// one state. `previous` is the list a Refresh replaces; the new one
    /// keeps its ticks.
    pub(super) fn start_back_annotate_read(
        &mut self,
        previous: Option<BackChangeList>,
    ) -> Task<Message> {
        start_dialog_read(self, previous)
    }

    /// Why Execute may not write the list shown, whose project went to
    /// another state since it was read.
    pub(crate) fn back_annotate_change_refusal(&self) -> Option<String> {
        change_refusal(self)
    }
}

fn start_dialog_read(app: &mut Signex, list: Option<BackChangeList>) -> Task<Message> {
    let Some(dialog) = app.ui_state.back_annotate.as_mut() else {
        return Task::none();
    };
    let docs = &app.document_state;
    let Some(board) = dialog.board.as_deref() else {
        return Task::none();
    };
    let project = docs.project_by_id(dialog.project);
    let has_board = docs.board_engine(board).is_some();
    let Some(project) = project.filter(|_| has_board) else {
        // The read says what is missing.
        return app.read_back_design(list);
    };
    let read = WholeRead::of_project(project, ProjectReads::SheetsAndBoards);
    let work = DialogRead {
        project: dialog.project,
        job: dialog.next_job(),
        list,
    };
    dialog.phase = Phase::Computing;
    dialog.validation = None;
    // A check of the old list can no longer land (its job is stale).
    dialog.checking = false;
    dialog.pending = None;
    app.start_settled(read, Box::new(work))
}

/// The dialog's read of `job` landed. `Some`: what it read no longer counts,
/// so it starts again and its result is dropped.
pub(super) fn read_again(app: &mut Signex, job: u64) -> Option<Task<Message>> {
    let dialog = app.ui_state.back_annotate.as_mut()?;
    if dialog.job != job {
        return None;
    }
    let hold = dialog.holds.read_again(&app.document_state)?;
    let again = DialogRead {
        project: dialog.project,
        job,
        list: dialog.list.clone(),
    };
    Some(app.start_again_settled(hold, Box::new(again)))
}

fn change_refusal(app: &Signex) -> Option<String> {
    let holds = &app.ui_state.back_annotate.as_ref()?.holds;
    let why = holds.change_refusal(&app.document_state)?;
    Some(why.localized(&app.ui_state.i18n).into_string())
}

impl SettledWork for DialogRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if !self.is_wanted(app) {
            return Task::none();
        }
        if let Some(dialog) = app.ui_state.back_annotate.as_mut() {
            dialog.holds.begin(hold);
        }
        app.read_back_design(self.list)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.is_wanted(app) {
            let shown = why.localized(&app.ui_state.i18n).into_string();
            app.fail_back_annotate(shown);
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}
