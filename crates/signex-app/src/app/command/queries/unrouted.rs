//! `query_unrouted_connections document= [net=]`: each unrouted connection
//! of a board, the lines of its ratsnest, with the net and both pads. The
//! lines are the ones the canvas draws and `board_status` counts: the
//! connection counts the board job keeps for the board's revision, never
//! worked out again here. Without them the query waits for that revision's
//! job (ADR-0006: no long pure work in `update`) and is answered when it
//! lands; a board changed or closed meanwhile refuses it. A same-net pour
//! whose fill failed predicts no connection and is named, so the reply
//! says its coverage is incomplete. Shape: `docs/CLI.md`, "Board queries".

use std::path::Path;

use iced::Task;
use pcb_geom::{ConnectionCounts, FailedFill, NetUnrouted, PadName, RatLine};
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_types::pcb::PcbBoard;

use super::{refused, text_operand};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::RatsnestKey;
use crate::app::state::queries::named_board;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// `query_unrouted_connections document= [net=]`: every connection
    /// still to route, or those of the one net named, each with its net and
    /// the pad at either end; once the board job lands when its counts for
    /// the board's revision are not kept yet.
    pub(super) fn query_unrouted_connections(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        query_unrouted_connections(self, command, args)
    }

    /// Answer the `query_unrouted_connections` waiting on the board whose
    /// job of `landed` landed (`failure` when it failed).
    pub(crate) fn answer_unrouted_queries(
        &mut self,
        landed: &RatsnestKey,
        failure: Option<&str>,
    ) -> Task<Message> {
        answer_unrouted_queries(self, landed, failure)
    }

    /// Refuse the `query_unrouted_connections` waiting on the board at
    /// `path`: its tab closed.
    pub(crate) fn refuse_unrouted_queries_of(&mut self, path: &Path) -> Task<Message> {
        refuse_unrouted_queries_of(self, path)
    }
}

/// One end of a connection: the pad as a person names it and where its
/// centre is, from the board origin, Y up, as every board readout gives it.
fn end_json(board: &PcbBoard, pad: &PadName, at: pcb_geom::PointNm) -> Value {
    let user = board.options.origin.to_user(at.to_mm());
    // A free pad belongs to no part.
    let designator = (!pad.designator.is_empty()).then_some(pad.designator.as_str());
    json!({
        "designator": designator,
        "pad": pad.pad,
        "at_mm": [user.x, user.y],
    })
}

/// A same-net pour whose fill failed: its id and the fill's reason.
fn failed_pour_json(fill: &FailedFill) -> Value {
    json!({ "zone": fill.zone.to_string(), "reason": fill.why.as_str() })
}

fn connection_json(
    board: &PcbBoard,
    net_name: &str,
    line: &RatLine,
    pads: &(PadName, PadName),
    unrouted: &NetUnrouted,
) -> Value {
    let (a, b) = (line.from.to_mm(), line.to.to_mm());
    let failed: Vec<Value> = unrouted.failed_pours.iter().map(failed_pour_json).collect();
    json!({
        "net": net_name,
        "net_number": line.net,
        "from": end_json(board, &pads.0, line.from),
        "to": end_json(board, &pads.1, line.to),
        "length_mm": (b.x - a.x).hypot(b.y - a.y),
        "pour_will_connect": unrouted.pour_will_connect,
        "failed_pours": failed,
    })
}

/// The board revision `args` asks about, with the answer from the counts
/// the board job kept for that revision; `None` while none are kept.
fn read_counts(app: &Signex, args: &CommandArgs) -> Result<(RatsnestKey, Option<Value>), String> {
    let (board, path, name) = named_board(
        &app.document_state,
        &app.call_context(()),
        args.operand("document"),
    )?;
    let wanted = match text_operand(args, "net").map(str::trim) {
        Some(net) => Some(
            pcb_geom::net_named(board, net)
                .ok_or_else(|| format!("{name} has no net named {net}"))?,
        ),
        None => None,
    };
    let revision = app.board_revision(&path);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    // Counts of other edge gaps (a rule edited since) are owed (#4389).
    let gaps = app.pour_edge_gaps_now(&path, board);
    let answer = (ratsnest.counts_keeping(&path, revision, &gaps))
        .map(|counts| answer_json(board, &name, wanted, counts));
    Ok(((path, revision), answer))
}

fn query_unrouted_connections(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let key = match read_counts(app, args) {
        Ok((_, Some(answer))) => return (CommandOutcome::Answered(answer), Task::none()),
        Ok((key, None)) => key,
        Err(why) => return refused(why),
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
        return match read_counts(app, args) {
            Ok((_, Some(answer))) => (CommandOutcome::Answered(answer), Task::none()),
            Ok((key, None)) => (not_worked_out(&key, None), Task::none()),
            Err(why) => refused(why),
        };
    }
    // Answered when the job of that revision lands: the one in flight, or
    // the one started here, whose counts the canvas then reads too.
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let work = app.start_board_work_for(key.clone());
    (app.interaction_state.pcb_ratsnest).wait_for_counts(key, waiting);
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
    args: &CommandArgs,
    (landed, failure): (&RatsnestKey, Option<&str>),
) -> Option<CommandOutcome> {
    let answer = match read_counts(app, args) {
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
        let (asked, waiting) = (query.key, query.waiting);
        let Some(outcome) = settled(app, &asked, &waiting.args, (landed, failure)) else {
            tasks.push(app.start_board_work_for(asked.clone()));
            (app.interaction_state.pcb_ratsnest).wait_for_counts(asked, waiting);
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

/// The answer to a query of `board` (named `name`), for the net `wanted`
/// or every net, from its connection `counts`.
fn answer_json(
    board: &PcbBoard,
    name: &str,
    wanted: Option<u32>,
    counts: &ConnectionCounts,
) -> Value {
    let net_name = |number: u32| {
        board
            .nets
            .iter()
            .find(|def| def.number == number)
            .map_or("", |def| def.name.as_str())
    };
    let asked = |net: &u32| wanted.is_none_or(|w| w == *net);
    let mut rows: Vec<Value> = Vec::new();
    for (net, unrouted) in counts.per_net.iter().filter(|(net, _)| asked(net)) {
        let lines = unrouted.lines.iter().zip(&unrouted.pads);
        rows.extend(
            lines.map(|(line, pads)| connection_json(board, net_name(*net), line, pads, unrouted)),
        );
    }
    // A failed pour leaves its net's coverage incomplete, routed or not.
    let mut failed: Vec<Value> = Vec::new();
    for (net, fills) in counts.failed_pours.iter().filter(|(net, _)| asked(net)) {
        failed.extend(fills.iter().map(|fill| {
            let mut pour = failed_pour_json(fill);
            pour["net"] = json!(net_name(*net));
            pour
        }));
    }
    json!({
        "document": name,
        "count": rows.len(),
        "connections": rows,
        "coverage_complete": failed.is_empty(),
        "failed_pours": failed,
    })
}
