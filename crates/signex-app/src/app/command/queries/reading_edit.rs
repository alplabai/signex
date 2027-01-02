//! An edit whose plan needs the sheets of its project, also those that are
//! not open (`DocumentState::edit_sheets`): they are read as a query reads
//! them (`super::reading`), and the command runs again on what was read. It
//! runs in the step that took the last read, so nothing moves in between.
//! With nothing to wait for, that is the step of the request itself.

use iced::Task;
use signex_i18n_ids::Translatable;

use super::reading::{ReadingRun, Round, as_asked, edit_run, park, round};
use crate::app::command::operand_handlers::run_on_right;
use crate::app::command::{CommandArgs, CommandOutcome, Ran};
use crate::app::core::ports::admission::RunRight;
use crate::app::state::reads::SheetReads;
use crate::app::state::{EditNeeds, EditSheets, ProjectId};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// Read what the plan of `command` asked for of `project` and run `command`
/// again, on the same right when nothing had to be waited for; work that
/// waits is asked again when it lands. `None` when it runs on that already,
/// or the project is closed.
pub(in crate::app::command) fn read_then_edit(
    app: &mut Signex,
    (command, right): (&AppCommandId, &RunRight),
    args: &CommandArgs,
    (project, needs): (ProjectId, EditNeeds),
) -> Option<Ran> {
    if app.document_state.agent_edits.sheets.is_some() {
        return None;
    }
    let mut run = edit_run(app, command, args, (project, needs))?;
    let sheets = match as_asked(app, &mut run, round) {
        Ok(Round::GoesOn(task) | Round::Answers(task)) => {
            let ticket = run.ticket();
            return Some((CommandOutcome::Deferred { ticket }, park(app, run, task)));
        }
        Ok(Round::Edits) => {
            let (.., reads) = run.into_parts();
            Ok(reads)
        }
        Err(why) => Err(why),
    };
    let sheets = EditSheets { project, sheets };
    Some(on_sheets(app, sheets, |app| {
        run_on_right(app, right, command, args)
    }))
}

/// The sheets of `run` are read: its command runs, and its caller is
/// answered.
pub(super) fn edit_on_sheets(app: &mut Signex, run: Box<ReadingRun>) -> Task<Message> {
    run_again(app, run, Ok)
}

/// The sheets of `run` were not read, for the reason `why`.
pub(super) fn edit_refused(
    app: &mut Signex,
    run: Box<ReadingRun>,
    why: Translatable,
) -> Task<Message> {
    run_again(app, run, |_| Err(why))
}

/// Run the command of `run` again on what `sheets` makes of its reads, gated
/// and journaled as one that did not wait.
fn run_again(
    app: &mut Signex,
    run: Box<ReadingRun>,
    sheets: impl FnOnce(SheetReads) -> Result<SheetReads, Translatable>,
) -> Task<Message> {
    let (waiting, serving, project, file, reads) = run.into_parts();
    let sheets = EditSheets {
        project,
        sheets: sheets(reads),
    };
    on_sheets(app, sheets, |app| {
        app.rerun_waiting(waiting, &file, serving).0
    })
}

/// `run` with `sheets` as what an edit's plan finds its sheets in.
fn on_sheets<R>(app: &mut Signex, sheets: EditSheets, run: impl FnOnce(&mut Signex) -> R) -> R {
    app.document_state.give_edit_sheets(Some(sheets));
    let ran = run(app);
    app.document_state.give_edit_sheets(None);
    ran
}
