//! The commands a handler returned, run on the sheet the edit acts on as one
//! undo step (#2704, question 9 of the ADR-0006 command inventory).

use std::path::Path;

use signex_engine::{Command, EngineNotice};
use signex_i18n_ids::MessageId;

use super::{DocumentState, SheetEdit};
use crate::app::core::event::{CoreEvent, NoticeBody};
use crate::app::core::mutation_outcome::MutationOutcome;

/// What a run of a handler's commands did, for the handler's answer and the
/// screen.
#[derive(Debug)]
#[must_use = "project the events"]
pub(crate) struct CommandsRun {
    pub(crate) outcome: MutationOutcome,
    /// Why nothing changed, when `outcome` is `Failed`.
    pub(crate) refusal: Option<String>,
    /// What the engine said of this run. A copy: Messages gets its lines from
    /// `events`, or at the commit of the transaction the run is in.
    pub(crate) notices: Vec<EngineNotice>,
    pub(crate) events: Vec<CoreEvent>,
}

/// How a list that holds exactly one command runs; several are always a batch.
#[derive(Clone, Copy)]
pub(crate) enum OneCommand {
    /// On its own: a command that is nothing but locked objects is refused, a
    /// typed value joins its typing run, and a refusal of the engine is logged
    /// as this line.
    Alone(MessageId),
    /// As a batch: a locked object is skipped and named, and the undo step is
    /// its own.
    Batch,
    /// As [`Self::Alone`], with no undo step: maintenance of a sheet as it
    /// loads, so the first Undo does not take back what nobody did. The
    /// engine refuses it once the sheet has a history.
    Unrecorded(MessageId),
}

impl DocumentState {
    /// Run `commands` on `sheet`, which the caller names: all of them as one
    /// undo step, or none when one is refused. A batch skips and names a
    /// locked object and has its own line for a refusal; `one` says whether a
    /// single command is a batch too, or leaves no undo step.
    pub(crate) fn run_edit_commands(
        &mut self,
        sheet: &Path,
        commands: Vec<Command>,
        one: OneCommand,
    ) -> CommandsRun {
        let mark = (self.engines.get(sheet)).map(|engine| engine.notice_mark());
        let edit = match (<[Command; 1]>::try_from(commands), one) {
            (Ok([command]), OneCommand::Alone(failure)) => {
                self.execute_on_edit_path(sheet, command, true, failure)
            }
            (Ok([command]), OneCommand::Batch) => {
                self.execute_batch_on_edit_path(sheet, vec![command])
            }
            (Ok([command]), OneCommand::Unrecorded(failure)) => {
                self.execute_on_edit_path(sheet, command, false, failure)
            }
            // A batch records its undo step, which this run must not leave.
            (Err(commands), OneCommand::Unrecorded(_)) if !commands.is_empty() => {
                let reason = "an edit without an undo step is one command";
                SheetEdit::failed(reason.to_string(), Vec::new())
            }
            (Err(commands), _) => self.execute_batch_on_edit_path(sheet, commands),
        };
        let SheetEdit {
            outcome,
            refusal,
            events,
        } = edit;
        // An open transaction holds the notices until its commit (no event).
        let notices = match (self.engines.get(sheet), mark) {
            (Some(engine), Some(mark)) if engine.in_transaction() => engine.notices_since(mark),
            _ => engine_notices_of(&events),
        };
        CommandsRun {
            outcome,
            refusal,
            notices,
            events,
        }
    }
}

/// The engine's own notices among an edit's events, in order.
pub(super) fn engine_notices_of(events: &[CoreEvent]) -> Vec<EngineNotice> {
    events
        .iter()
        .filter_map(|event| match event {
            CoreEvent::Notice(notice) => match &notice.body {
                NoticeBody::Engine(engine) => Some(engine.clone()),
                NoticeBody::Text(_) => None,
            },
            CoreEvent::DocumentChanged(_) => None,
        })
        .collect()
}
