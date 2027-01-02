//! The shell half of a query over a board's connection counts
//! (`state::queries::CountingQuery`, `query_unrouted_connections`). The
//! counts are those the board job keeps for the board's revision, never
//! worked out again here. Without them the query waits for that revision's
//! job (ADR-0006: no long pure work in `update`) and is answered when it
//! lands; a board changed or closed meanwhile refuses it.

use std::path::Path;

use iced::Task;
use serde_json::Value;
use signex_i18n::{Translatable, ids};

use super::{in_words, refusal_outcome};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::RatsnestKey;
use crate::app::state::queries::{CountingQuery, QueryRefusal};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Answer the queries waiting on the board whose job of `landed` landed
    /// (`failure` when it failed).
    pub(crate) fn answer_unrouted_queries(
        &mut self,
        landed: &RatsnestKey,
        failure: Option<&str>,
    ) -> Task<Message> {
        answer_unrouted_queries(self, landed, failure)
    }

    /// Refuse the queries waiting on the board at `path`: its tab closed.
    pub(crate) fn refuse_unrouted_queries_of(&mut self, path: &Path) -> Task<Message> {
        refuse_unrouted_queries_of(self, path)
    }
}

/// The board revision `args` asks about, with the core's answer from the
/// counts the board job kept for that revision; `None` while none are kept.
fn read_counts(
    app: &Signex,
    query: CountingQuery,
    args: &CommandArgs,
) -> Result<(RatsnestKey, Option<Value>), QueryRefusal> {
    let docs = &app.document_state;
    let call = app.call_context(());
    let path = (query.board)(docs, &call, args.operand_values())?;
    let revision = app.board_revision(&path);
    let key = (path, revision);
    let Some(board) = docs.pcb_board(&key.0) else {
        return Ok((key, None));
    };
    // Counts of other edge gaps (a rule edited since) are owed (#4389).
    let gaps = app.pour_edge_gaps_now(&key.0, board);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let answer = (ratsnest.counts_keeping(&key.0, key.1, &gaps))
        .map(|counts| (query.answer)(docs, &call, args.operand_values(), counts))
        .transpose()?;
    Ok((key, answer.map(in_words)))
}

/// Ask `query` for `command`: answered now when the counts are kept, else
/// once the board job lands.
pub(super) fn ask(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    query: CountingQuery,
) -> (CommandOutcome, Task<Message>) {
    let key = match read_counts(app, query, args) {
        Ok((_, Some(answer))) => return (CommandOutcome::Answered(answer), Task::none()),
        Ok((key, None)) => key,
        Err(why) => return (refusal_outcome(why), Task::none()),
    };
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    if ratsnest.job_failed(&key) {
        return (not_worked_out(&key, None), Task::none());
    }
    if ratsnest.runs_inline() {
        // A headless run has no window to keep answering: the board
        // job's pass runs here, its counts kept as a job's are.
        if let Some(board) = app.document_state.pcb_board(&key.0) {
            let gaps = app.pour_edge_gaps_now(&key.0, board);
            let one = pcb_geom::OneWorker;
            let counts = pcb_geom::fills_and_rats_keeping_edges_on(board, None, &gaps, &one).counts;
            (app.interaction_state.pcb_ratsnest).keep_counts(key.clone(), gaps, counts);
        }
        let outcome = match read_counts(app, query, args) {
            Ok((_, Some(answer))) => CommandOutcome::Answered(answer),
            Ok((key, None)) => not_worked_out(&key, None),
            Err(why) => refusal_outcome(why),
        };
        return (outcome, Task::none());
    }
    // Answered when the job of that revision lands: the one in flight, or
    // the one started here, whose counts the canvas then reads too.
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let work = app.start_board_work_for(key.clone());
    (app.interaction_state.pcb_ratsnest).wait_for_counts(key, query, waiting);
    (CommandOutcome::Deferred { ticket }, work)
}

/// The refusal of a query whose counts could not be worked out, with the
/// job's reason when it gave one.
fn not_worked_out(key: &RatsnestKey, reason: Option<&str>) -> CommandOutcome {
    let board = key.0.display().to_string();
    let reason = match reason {
        Some(reason) => Translatable::new(ids::BOARD_STATUS_UPDATE_FAILED)
            .arg("board", board)
            .arg("reason", reason),
        None => Translatable::new(ids::BOARD_STATUS_UNROUTED_NOT_WORKED_OUT).arg("board", board),
    };
    CommandOutcome::Disabled { reason }
}

/// What a query waiting for the counts of `asked` comes to now that a job
/// of its board landed (`failure` when the job of `landed` failed): `None`
/// while it still waits. A board changed, closed or renamed meanwhile
/// refuses it: its answer would be of another board.
fn settled(
    app: &Signex,
    asked: &RatsnestKey,
    (query, args): (CountingQuery, &CommandArgs),
    (landed, failure): (&RatsnestKey, Option<&str>),
) -> Option<CommandOutcome> {
    let answer = match read_counts(app, query, args) {
        Ok((key, answer)) if key == *asked => answer,
        Ok(_) | Err(_) => return Some(wait_ended(&asked.0)),
    };
    if let Some(answer) = answer {
        return Some(CommandOutcome::Answered(answer));
    }
    if landed == asked && failure.is_some() {
        return Some(not_worked_out(asked, failure));
    }
    let failed = app.interaction_state.pcb_ratsnest.job_failed(asked);
    failed.then(|| not_worked_out(asked, None))
}

/// Answer the queries waiting on the board of `landed`, whose job just
/// landed; one that still waits starts its revision's job if none runs.
fn answer_unrouted_queries(
    app: &mut Signex,
    landed: &RatsnestKey,
    failure: Option<&str>,
) -> Task<Message> {
    let owed = (app.interaction_state.pcb_ratsnest).take_waiting_counts(&landed.0);
    let mut tasks = Vec::with_capacity(owed.len());
    for query in owed {
        let (asked, waiting, query) = (query.key, query.waiting, query.query);
        let ask = (query, &waiting.args);
        let Some(outcome) = settled(app, &asked, ask, (landed, failure)) else {
            tasks.push(app.start_board_work_for(asked.clone()));
            (app.interaction_state.pcb_ratsnest).wait_for_counts(asked, query, waiting);
            continue;
        };
        tasks.push(app.finish_completed_command(waiting, &asked.0, |_| outcome));
    }
    Task::batch(tasks)
}

/// Refuse the queries waiting on the board at `path`: its tab closed.
fn refuse_unrouted_queries_of(app: &mut Signex, path: &Path) -> Task<Message> {
    let owed = (app.interaction_state.pcb_ratsnest).take_waiting_counts(path);
    let tasks: Vec<_> = (owed.into_iter())
        .map(|query| {
            let outcome = wait_ended(path);
            app.finish_completed_command(query.waiting, path, |_| outcome)
        })
        .collect();
    Task::batch(tasks)
}

/// The refusal of a query whose board changed, closed or was renamed
/// while it waited.
fn wait_ended(path: &Path) -> CommandOutcome {
    let reason = Translatable::new(ids::BOARD_STATUS_UNROUTED_WAIT_ENDED)
        .arg("board", path.display().to_string());
    CommandOutcome::Disabled { reason }
}
