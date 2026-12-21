//! The copper `set_footprint_position` dragged (docs/DECISIONS.md,
//! 2026-12-20). The move takes the track and copper arc ends on the moved
//! pads along as a drag does; the answer lists each track and arc it moved
//! or bent, by id and net, under `dragged`. Dragged copper that now touches
//! copper of another net (a new DRC short on it, `copper_findings`) is said
//! as a WARN line in Messages. A move that drags nothing answers as before.
//! A move that drags copper answers once that check lands off the UI thread
//! (#4114, `copper_findings`). See `docs/CLI.md`, "Placing footprints on a
//! board".

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_drc::ViolationKind;
use signex_types::check::Finding;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::board_route_operands::net_value;
use super::copper_findings::{self, CheckFailure, CheckResult, CheckedAnswer, CopperCheck};
use super::drc_coverage;
use super::{CommandArgs, CommandOutcome, Ran};
use crate::app::Signex;
use crate::app::agent::CheckedEdit;
use crate::keymap::AppCommandId;

/// The command whose moves drag copper.
const MOVE: &str = "set_footprint_position";

fn answered(answer: Value) -> Ran {
    (CommandOutcome::Answered(answer), Task::none())
}

/// What a move that may drag copper keeps from before it lands: the board
/// as it was, and the command its answer waits on.
pub(super) struct DragStart {
    before: PcbBoard,
    command: AppCommandId,
}

/// The [`DragStart`] of a move of `board`, or why the move is refused.
pub(super) fn drag_start(board: &PcbBoard) -> Result<DragStart, Ran> {
    Ok(DragStart {
        before: board.clone(),
        command: copper_findings::checked_command(MOVE)?,
    })
}

/// The tracks and copper arcs of `after` that `before` did not have, or
/// whose points moved, each with its net.
fn dragged(before: &PcbBoard, after: &PcbBoard) -> Vec<(Uuid, u32)> {
    let tracks: BTreeMap<Uuid, [Point; 2]> = (before.segments.iter())
        .map(|track| (track.uuid, [track.start, track.end]))
        .collect();
    let arcs: BTreeMap<Uuid, [Point; 3]> = (before.free.arcs.iter())
        .map(|arc| (arc.uuid, [arc.start, arc.mid, arc.end]))
        .collect();
    let moved_tracks = (after.segments.iter())
        .filter(|track| tracks.get(&track.uuid) != Some(&[track.start, track.end]))
        .map(|track| (track.uuid, track.net));
    let moved_arcs = (after.free.arcs.iter())
        .filter(|arc| arcs.get(&arc.uuid) != Some(&[arc.start, arc.mid, arc.end]))
        .map(|arc| (arc.uuid, arc.net));
    moved_tracks.chain(moved_arcs).collect()
}

/// The answer of a move of the board at `path` (`start` is from before it)
/// run with `args`: with `dragged` when it took copper along, and then
/// answered once the check of that copper lands, which warns of each piece
/// that now touches another net's copper (`warn_of`).
pub(super) fn answer_drag(
    app: &mut Signex,
    (args, path): (&CommandArgs, &Path),
    start: DragStart,
    mut answer: Value,
) -> Ran {
    let DragStart { before, command } = start;
    let Some(after) = app.document_state.pcb_board(path) else {
        return answered(answer);
    };
    let moved = dragged(&before, after);
    if moved.is_empty() {
        return answered(answer);
    }
    let listed: Vec<Value> = (moved.iter())
        .map(|(id, net)| json!({"id": id.to_string(), "net": net_value(after, *net)}))
        .collect();
    answer["dragged"] = json!(listed);
    let ids: BTreeSet<String> = moved.iter().map(|(id, _)| id.to_string()).collect();
    match new_findings(app, path, before, after, &ids) {
        Ok(check) => {
            let edit = CheckedEdit {
                command: &command,
                args,
                board: path,
                answer,
                shape: CheckedAnswer::Drag(ids),
            };
            copper_findings::start_check(app, edit, check)
        }
        Err(failure) => {
            let found = Err(failure);
            drc_coverage::answer(&mut answer, &found);
            warn_of(&found, &ids);
            answered(answer)
        }
    }
}

/// The check of the dragged copper `ids`: the findings on it that the
/// board after the move has and the board before it did not. The dragged
/// copper keeps its ids, so the check before the move tells its old
/// findings from the new ones. The rules are compiled once, for both boards.
fn new_findings(
    app: &Signex,
    path: &Path,
    before: PcbBoard,
    after: &PcbBoard,
    ids: &BTreeSet<String>,
) -> Result<CopperCheck, CheckFailure> {
    let rules = copper_findings::board_rules(app, path, after)?;
    Ok(CopperCheck::new(
        path,
        rules,
        Some(before),
        after,
        ids.clone(),
    ))
}

/// What the landed check of the `dragged` copper says in Messages: a WARN
/// line per new short on it, one more when the check did not cover the
/// whole board (#4141), or that the copper was not checked. The shorts of
/// an incomplete check are what it found on the part it covered.
pub(super) fn warn_of(found: &CheckResult, dragged: &BTreeSet<String>) {
    match found {
        Ok(checked) => {
            let findings = checked.complete().unwrap_or_else(|| checked.partial());
            warn_shorts(findings, dragged, checked.coverage().is_novelty_certain());
            if let Some(gaps) = drc_coverage::gaps_said(checked.coverage()) {
                crate::diagnostics::log_worded_warning(format!(
                    "The check of the copper the footprint move dragged is incomplete: {gaps}"
                ));
            }
        }
        Err(failure) => crate::diagnostics::log_worded_warning(format!(
            "The copper the footprint move dragged was not checked: {}",
            failure.why
        )),
    }
}

/// One WARN line per piece of dragged copper in each short; a short is
/// said to be new only when the check before the move covered the board
/// (`is_new`), since otherwise the board may have had it already (#4141).
fn warn_shorts(findings: &[Finding], moved: &BTreeSet<String>, is_new: bool) {
    let shorts = (findings.iter()).filter(|f| f.rule == ViolationKind::Short.rule_id());
    for short in shorts {
        for track in short.items.iter().filter(|item| moved.contains(*item)) {
            let message = &short.message;
            // Worded, so Messages keeps the uncertainty and the short whole.
            crate::diagnostics::log_worded_warning(if is_new {
                format!(
                    "Track {track}, dragged by the move, now touches another net's copper ({message})"
                )
            } else {
                format!(
                    "Track {track}, dragged by the move, touches another net's copper; whether \
                     the move made this short is uncertain, the check before it was incomplete \
                     ({message})"
                )
            });
        }
    }
}
