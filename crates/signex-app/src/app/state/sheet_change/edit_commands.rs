//! The commands a handler returned, run on the sheet the edit acts on as one
//! undo step (#2704, question 9 of the ADR-0006 command inventory).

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

impl DocumentState {
    /// Run `commands` on the sheet the edit acts on: all of them as one undo
    /// step, or none when one is refused. A locked object is skipped and
    /// named; one command that is nothing but locked objects is refused. One
    /// command the engine refuses is logged as `failure`; several have the
    /// batch's own line.
    pub(crate) fn run_edit_commands(
        &mut self,
        commands: Vec<Command>,
        failure: MessageId,
    ) -> CommandsRun {
        let mark = self.edit_engine().map(|engine| engine.notice_mark());
        let edit = match <[Command; 1]>::try_from(commands) {
            Ok([command]) => self.execute_on_edit_path(command, true, failure),
            Err(commands) => self.execute_batch_on_edit_path(commands),
        };
        let SheetEdit {
            outcome,
            refusal,
            events,
        } = edit;
        // An open transaction holds the notices until its commit (no event).
        let notices = match (self.edit_engine(), mark) {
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
