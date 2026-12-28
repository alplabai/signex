//! #2936: board footprints moved by id on the board `document` names, from
//! the command line or a running Signex. Points are read in the board's own
//! frame (from the board origin, Y up), as Properties and `measure_board`
//! show them.
//!
//! A position moves as a drag moves the footprint, as one board undo step:
//! the track ends on its pads follow, bent by the `corner` operand, 45° end
//! when left out (#3495). A locked footprint refuses the whole edit with the
//! reason, and nothing changes. The answer is each footprint as it is after
//! the edit and the tracks and arcs it dragged (`dragged_tracks`). Rotation
//! and side plan in the core (`state/commands/footprints.rs`).

use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::footprint_place::{self, FootprintPlace};
use signex_i18n::{RenderTranslatable, ids, t};
use signex_types::corner::CornerRule;
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::state::commands::footprints;
use crate::app::state::pcb_edit::CheckedStep;

use super::Ran;

fn refused(reason: impl Into<String>) -> Ran {
    (footprint_refused(reason), Task::none())
}

/// A footprint command's refusal, the reason under the catalog's "not
/// changed" line; `footprint_assign_operands` shares it.
pub(super) fn footprint_refused(why: impl Into<String>) -> CommandOutcome {
    let reason =
        signex_i18n::Translatable::new(ids::PCB_FOOTPRINT_COMMAND_REFUSED).arg("why", why.into());
    CommandOutcome::Disabled { reason }
}

use super::operand_str as text;

pub(super) use footprints::footprint_answer;

/// The footprints the edit names: `ids` (uuids or designators), `id` (a
/// uuid) or `designator`, exactly one of them.
pub(super) fn named_footprints(
    app: &Signex,
    path: &Path,
    args: &CommandArgs,
) -> Result<Vec<Uuid>, String> {
    footprints::named_footprints(&app.document_state, path, args.operand_values())
}

/// The board point `x,y` of the board's frame stands for, in the model's.
fn model_point(board: &PcbBoard, x: f64, y: f64) -> Point {
    board.options.origin.from_user(Point::new(x, y))
}

/// `points=x,y;x,y`: one point per footprint of `ids`, in the board frame.
/// The list is read by the one point-list reader (`mm_points`); a point the
/// board file cannot store is refused.
fn parse_points(textual: &str) -> Result<Vec<(f64, f64)>, String> {
    let points = super::mm_points(textual)
        .ok_or_else(|| format!("`points` must be x,y;x,y in mm, not `{textual}`"))?;
    points
        .into_iter()
        .map(|p| {
            let stored = |mm: f64| mm_as_stored_nm(mm).is_some();
            (stored(p.x) && stored(p.y))
                .then_some((p.x, p.y))
                .ok_or_else(|| {
                    format!("`{},{}` in `points` is outside the board's range", p.x, p.y)
                })
        })
        .collect()
}

/// Where each named footprint goes, in the model's frame.
fn places(
    board: &PcbBoard,
    ids: &[Uuid],
    args: &CommandArgs,
) -> Result<Vec<FootprintPlace>, String> {
    let points = match (args.operand("at"), text(args, "points")) {
        (Some(OperandValue::Point(x, y)), None) if ids.len() == 1 => vec![(*x, *y)],
        (None, Some(points)) => parse_points(points)?,
        (Some(OperandValue::PinRef { .. }), _) => {
            return Err("`at` is a board point x,y, not a pin reference".into());
        }
        _ => {
            return Err(
                "give `at` for one footprint, or `points` with one x,y per id of `ids`".into(),
            );
        }
    };
    if points.len() != ids.len() {
        return Err(format!(
            "`points` has {} points for {} footprints",
            points.len(),
            ids.len()
        ));
    }
    Ok(ids
        .iter()
        .zip(points)
        .map(|(&footprint, (x, y))| FootprintPlace {
            footprint,
            to: model_point(board, x, y),
        })
        .collect())
}

/// Run the move `commands` on the board at `path` as one undo step. Whether
/// the board changed.
fn run_position_step(
    app: &mut Signex,
    path: &Path,
    commands: Vec<BoardCommand>,
) -> Result<bool, String> {
    if commands.is_empty() {
        return Ok(false);
    }
    let revision = app
        .document_state
        .board_engine(path)
        .map(|engine| engine.revision())
        .ok_or("the board is not open")?;
    let label = t!(app.ui_state.i18n, ids::PCB_COMPONENT_POSITION).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    app.execute_board_commands(path, commands, Some(step))
        .map(|patches| !patches.is_empty())
        .map_err(|error| error.to_string())
}

/// The commands that take the footprints `ids` to the points `args` gives.
fn position_commands(
    board: &PcbBoard,
    ids: &[Uuid],
    args: &CommandArgs,
    rule: CornerRule,
) -> Result<Vec<BoardCommand>, String> {
    let places = places(board, ids, args)?;
    let corner = pcb_geom::stretch_rule(rule);
    let mut new_ids = crate::app::engine_ids::app_ids();
    footprint_place::position_commands(board, &places, corner, &mut new_ids)
        .map_err(|refusal| refusal.to_string())
}

/// `set_footprint_position document=<board> id=<uuid> at=x,y` (or
/// `designator=`, or `ids=` with `points=x,y;..`): each footprint's origin
/// to its point, as a drag takes it there. The tracks on its pads bend by
/// `corner` (45° end when left out, as the route commands', #3495; #2987),
/// never by the session's tool state.
pub(super) fn set_footprint_position(app: &mut Signex, args: &CommandArgs) -> Ran {
    let rule = match text(args, "corner") {
        Some(name) => match super::board_route_operands::corner_rule(name) {
            Ok(rule) => rule,
            Err(reason) => return refused(reason.render_en_us()),
        },
        None => CornerRule::BOARD_ROUTING_DEFAULT,
    };
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let ids = match named_footprints(app, &path, args) {
        Ok(ids) => ids,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let commands = match position_commands(board, &ids, args, rule) {
        Ok(commands) => commands,
        Err(reason) => return refused(reason),
    };
    let before = match super::dragged_tracks::drag_start(board) {
        Ok(before) => before,
        Err(refusal) => return refusal,
    };
    let changed = match run_position_step(app, &path, commands) {
        Ok(changed) => changed,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let mut answer = if args.operand("ids").is_some() {
        let footprints: Vec<Value> = ids.iter().map(|id| footprint_answer(board, *id)).collect();
        json!({ "footprints": footprints })
    } else {
        footprint_answer(board, ids[0])
    };
    answer["document"] = json!(path.display().to_string());
    answer["changed"] = json!(changed);
    super::dragged_tracks::answer_drag(app, (args, &path), before, answer)
}

#[cfg(test)]
#[path = "footprint_rotation_snap_tests.rs"]
mod rotation_snap_tests;

#[cfg(test)]
#[path = "footprint_drag_answer_tests.rs"]
mod drag_answer_tests;
