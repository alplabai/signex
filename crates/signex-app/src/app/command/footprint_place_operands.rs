//! #2936: board footprints moved, turned and flipped by id on the board
//! `document` names, from the command line or a running Signex. Points are
//! read in the board's own frame (from the board origin, Y up), as
//! Properties and `measure_board` show them.
//!
//! Each command builds its edit with the engine function its GUI surface
//! uses, and runs it as one board undo step: a position moves as a drag
//! moves the footprint (the track ends on its pads follow, bent by the
//! `corner` operand, 45° end when left out, #3495); a rotation and a side
//! are what the
//! Component view's Rotation and Layer rows set. A locked footprint refuses
//! the whole edit with the reason, and nothing changes. The answer is each
//! footprint as it is after the edit; a move's also lists the tracks and
//! arcs it dragged (`dragged_tracks`).

use std::collections::BTreeSet;
use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::component::{self, LocationField, RotationSnap};
use signex_engine::pcb::footprint_place::{self, FootprintPlace};
use signex_engine::pcb::placement;
use signex_i18n::{MessageId, RenderTranslatable, ids, t};
use signex_types::corner::CornerRule;
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::BoardSide;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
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

/// The side as the operand and the answer write it.
pub(super) fn side_id(side: BoardSide) -> &'static str {
    match side {
        BoardSide::Top => "top",
        BoardSide::Bottom => "bottom",
    }
}

fn side_of_id(text: &str) -> Option<BoardSide> {
    [BoardSide::Top, BoardSide::Bottom]
        .into_iter()
        .find(|side| side_id(*side) == text.trim())
}

/// One footprint as the answer carries it, in the board's own frame.
pub(super) fn footprint_answer(board: &PcbBoard, id: Uuid) -> Value {
    let Some(fp) = board.footprints.iter().find(|fp| fp.uuid == id) else {
        return Value::Null;
    };
    let at = board.options.origin.to_user(fp.position);
    json!({
        "id": fp.uuid,
        "designator": fp.reference,
        "position": {"x": at.x, "y": at.y},
        "rotation": fp.rotation,
        "side": side_id(component::side_of(fp)),
    })
}

/// The footprints the edit names: `ids` (uuids or designators), `id` (a
/// uuid) or `designator`, exactly one of them.
pub(super) fn named_footprints(
    app: &Signex,
    path: &Path,
    args: &CommandArgs,
) -> Result<Vec<Uuid>, String> {
    let given = ["ids", "id", "designator"]
        .into_iter()
        .filter(|name| args.operand(name).is_some())
        .count();
    if given != 1 {
        return Err("name the footprints once: `id`, `designator` or `ids`".into());
    }
    if let Some(listed) = super::footprint_ids(app, path, args) {
        return listed;
    }
    if let Some(id) = text(args, "id") {
        let id = Uuid::parse_str(id.trim()).map_err(|_| format!("`id` {id} is not a uuid"))?;
        return Ok(vec![id]);
    }
    let typed = text(args, "designator").unwrap_or_default();
    // `-QAC1`, as the designator is shown, names the stored `QAC1` (#1416).
    let designator = app.document_state.stored_reference_for(path, typed);
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or("the board is not open")?;
    placement::by_designator(board, designator).map(|id| vec![id])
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

impl Signex {
    /// Run `commands` on the board at `path` as one undo step labelled
    /// `label`. Whether the board changed.
    fn run_footprint_step(
        &mut self,
        path: &Path,
        label: MessageId,
        commands: Vec<BoardCommand>,
    ) -> Result<bool, String> {
        run_footprint_step(self, path, label, commands)
    }
}

fn run_footprint_step(
    app: &mut Signex,
    path: &Path,
    label: MessageId,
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
    let label = t!(app.ui_state.i18n, label).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: revision,
    };
    app.execute_board_commands(path, commands, Some(step))
        .map(|patches| !patches.is_empty())
        .map_err(|error| error.to_string())
}

/// Whether an edit's answer lists the copper it dragged
/// (`dragged_tracks`): only a move takes tracks and arcs along.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Drags {
    Listed,
    Unlisted,
}

/// The edit the operands name, run: the board, the footprints and whether
/// it changed, or why not; with `drags` listed, the tracks it dragged
/// (`dragged_tracks`).
fn run(
    app: &mut Signex,
    args: &CommandArgs,
    label: MessageId,
    drags: Drags,
    build: impl FnOnce(&Signex, &PcbBoard, &[Uuid]) -> Result<Vec<BoardCommand>, String>,
) -> Ran {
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
    let commands = match build(app, board, &ids) {
        Ok(commands) => commands,
        Err(reason) => return refused(reason),
    };
    let before = (drags == Drags::Listed).then(|| board.clone());
    let changed = match app.run_footprint_step(&path, label, commands) {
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
    if let Some(before) = &before {
        super::dragged_tracks::answer_drag(app, &path, before, &mut answer);
    }
    (CommandOutcome::Answered(answer), Task::none())
}

fn id_set(ids: &[Uuid]) -> BTreeSet<Uuid> {
    ids.iter().copied().collect()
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
    run(
        app,
        args,
        ids::PCB_COMPONENT_POSITION,
        Drags::Listed,
        move |_, board, ids| {
            let corner = pcb_geom::stretch_rule(rule);
            let places = places(board, ids, args)?;
            let mut new_ids = crate::app::engine_ids::app_ids();
            footprint_place::position_commands(board, &places, corner, &mut new_ids)
                .map_err(|refusal| refusal.to_string())
        },
    )
}

/// `set_footprint_rotation document=<board> id=<uuid> degrees=<deg>`: the
/// rotation the Component view's Rotation row sets, each footprint turning
/// about its own origin. Any angle within ±360 is taken and stored in
/// 0..360, as the row stores it (#3027). `snap=true` lands it on the
/// board angle step, as the row does (#3672); without `snap`, or with the
/// step Off, the angle is exact.
pub(super) fn set_footprint_rotation(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(OperandValue::Angle(degrees)) = args.operand("degrees").cloned() else {
        return refused("`set_footprint_rotation` needs the operand `degrees`");
    };
    let snap = match args.operand("snap") {
        Some(OperandValue::Bool(true)) => RotationSnap::BoardStep,
        _ => RotationSnap::Exact,
    };
    run(
        app,
        args,
        ids::PCB_COMPONENT_ROTATION,
        Drags::Unlisted,
        move |_, board, ids| {
            let field = LocationField::Rotation;
            component::location_commands_snapped(board, &id_set(ids), field, degrees, snap)
                .map_err(|refusal| refusal.to_string())
        },
    )
}

/// `set_footprint_side document=<board> id=<uuid> side=top|bottom`: each
/// footprint flipped onto that side, as the Component view's Layer row does.
pub(super) fn set_footprint_side(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(side) = text(args, "side").and_then(side_of_id) else {
        return refused("`side` is `top` or `bottom`");
    };
    run(
        app,
        args,
        ids::PCB_COMPONENT_LAYER,
        Drags::Unlisted,
        |_, board, ids| {
            component::side_commands(board, &id_set(ids), side)
                .map_err(|refusal| refusal.to_string())
        },
    )
}

#[cfg(test)]
#[path = "footprint_rotation_snap_tests.rs"]
mod rotation_snap_tests;

#[cfg(test)]
#[path = "footprint_drag_answer_tests.rs"]
mod drag_answer_tests;
