//! `set_footprint_position` (#2936): board footprints moved by id. Points are
//! read in the board's own frame (from the board origin, Y up), as Properties
//! and `measure_board` show them.
//!
//! A footprint moves as a drag moves it: the track ends on its pads follow,
//! bent by the `corner` operand, 45° end when left out (#3495). A locked
//! footprint refuses the whole edit. The answer lists the tracks and arcs it
//! dragged and waits for the check of them (`board_then_check`).

use signex_engine::pcb::footprint_place::{self, FootprintPlace};
use signex_i18n_ids::ids;
use signex_types::corner::CornerRule;
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::board::BoardPlan;
use super::board_route::operands::corner_rule;
use super::board_then_check::{AskedCopper, BoardThenCheckPlan, CopperAsk};
use super::footprints::{footprints_after_run, named_footprints, not_changed};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::mm_points;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `set_footprint_position document=<board> id=<uuid> at=x,y` (or
    /// `designator=`, or `ids=` with `points=x,y;..`): each footprint's
    /// origin to its point, as one undo step. The tracks bend by `corner`,
    /// never by the session's tool state (#2987).
    pub(super) fn plan_set_footprint_position(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_move(self, call, operands).map_err(not_changed)
    }
}

fn plan_move(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    let rule = (text(operands, "corner").map(corner_rule))
        .transpose()
        .map_err(PlanRefusal::Named)?
        .unwrap_or(CornerRule::BOARD_ROUTING_DEFAULT);
    let (path, board) = docs.editable_output_board(call, operands)?;
    let footprints = named_footprints(docs, &path, operands)?;
    let places = places(board, &footprints, operands)?;
    let corner = pcb_geom::stretch_rule(rule);
    let commands = footprint_place::position_commands(board, &places, corner, &mut &call.ids)
        .map_err(|refusal| refusal.to_string())?;
    let before = board.clone();
    Ok(CommandPlan::BoardThenCheck(BoardThenCheckPlan {
        edit: BoardPlan {
            board: path,
            commands,
            label: Some(ids::PCB_COMPONENT_POSITION),
            refused_as: Some(ids::PCB_FOOTPRINT_COMMAND_REFUSED),
            logs_refusal: false,
            notices: Vec::new(),
            answer: footprints_after_run(footprints, operands.contains_key("ids")),
        },
        tool: None,
        check: Box::new(CopperAsk {
            rules: None,
            preview: None,
            copper: AskedCopper::Dragged { before },
        }),
    }))
}

/// Where each named footprint goes, in the model's frame.
fn places(
    board: &PcbBoard,
    ids: &[Uuid],
    operands: &OperandValues,
) -> Result<Vec<FootprintPlace>, String> {
    let points = match (operands.get("at"), text(operands, "points")) {
        (Some(OperandValue::Point(x, y)), None) if ids.len() == 1 => vec![Point::new(*x, *y)],
        (None, Some(points)) => listed_points(points)?,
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
    Ok((ids.iter().zip(points))
        .map(|(&footprint, at)| FootprintPlace {
            footprint,
            to: board.options.origin.from_user(at),
        })
        .collect())
}

/// `points=x,y;x,y`: one point per footprint of `ids`, in the board frame. A
/// point the board file cannot store is refused.
fn listed_points(typed: &str) -> Result<Vec<Point>, String> {
    let points =
        mm_points(typed).ok_or_else(|| format!("`points` must be x,y;x,y in mm, not `{typed}`"))?;
    let stored = |mm: f64| mm_as_stored_nm(mm).is_some();
    match points.iter().find(|p| !(stored(p.x) && stored(p.y))) {
        Some(p) => Err(format!(
            "`{},{}` in `points` is outside the board's range",
            p.x, p.y
        )),
        None => Ok(points),
    }
}
