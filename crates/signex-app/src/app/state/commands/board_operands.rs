//! What the commands that add an object to a board (#4418) read from their
//! operands: points in mm from the board origin with Y up, the layer, lengths
//! and turns. Nothing here reads what a window shows.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::PcbLayer;

use super::PlanRefusal;
use super::board_layers::{board_copper_layer, board_copper_names};
use super::board_outline::point;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::storable_point;
use crate::app::state::queries::text;

/// `typed`, a point from the board origin, in the board's own coordinates;
/// refused when the board file cannot store it.
pub(super) fn from_origin(board: &PcbBoard, typed: Point) -> Result<Point, PlanRefusal> {
    storable_point(board.options.origin.from_user(typed)).map_err(PlanRefusal::Named)
}

/// The board point the operand `name` gives.
pub(super) fn board_point(
    board: &PcbBoard,
    operands: &OperandValues,
    name: &str,
) -> Result<Point, PlanRefusal> {
    let typed = point(operands, name)?.ok_or_else(|| missing(name))?;
    from_origin(board, typed)
}

/// The refusal of a call without the operand `name`.
pub(super) fn missing(name: &str) -> String {
    format!("needs the operand `{name}`")
}

/// The layer the operand `layer` names; copper only when the board has it.
pub(super) fn board_layer(
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<PcbLayer, PlanRefusal> {
    let token = text(operands, "layer").ok_or_else(|| missing("layer"))?;
    match parse_pcb_layer(token.trim()) {
        Some(PcbLayer::Copper(_)) => board_copper_layer(board, token)
            .map(PcbLayer::Copper)
            .map_err(PlanRefusal::Named),
        Some(layer) => Ok(layer),
        None => Err(format!(
            "`{token}` is not a board layer name; this board's copper layers are {}",
            board_copper_names(board)
        )
        .into()),
    }
}

/// The length operand `name`, in mm.
pub(super) fn length(operands: &OperandValues, name: &str) -> Option<f64> {
    match operands.get(name) {
        Some(OperandValue::Length(mm)) => Some(*mm),
        _ => None,
    }
}

/// The turn `degrees` gives, from 0 up to 360, as Properties stores one.
pub(super) fn turn(operands: &OperandValues) -> Option<f64> {
    match operands.get("degrees") {
        Some(OperandValue::Angle(degrees)) => Some(degrees.rem_euclid(360.0)),
        _ => None,
    }
}
