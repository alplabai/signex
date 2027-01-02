//! What the commands that add an object to a board (#4418) read from their
//! operands: points in mm from the board origin with Y up, the layer, lengths
//! and turns. Nothing here reads what a window shows.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::PcbLayer;

use super::PlanRefusal;
use super::board_layers::{board_copper_layer, board_layer_refusal};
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
/// A name that is no layer is refused naming the board's layers (#4120).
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
        None => Err(PlanRefusal::Named(board_layer_refusal(board, token))),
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

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::{RenderTranslatable, ids};
    use signex_types::pcb::LayerDef;

    fn board(names: &[&str]) -> PcbBoard {
        let mut board = signex_types::project::SetupProfile::Standard
            .pcb(2)
            .new_board();
        board.layers = (names.iter().enumerate())
            .map(|(i, name)| LayerDef {
                id: i as u8,
                name: (*name).to_string(),
                layer_type: "signal".to_string(),
                display_name: String::new(),
            })
            .collect();
        board
    }

    fn layer_of(board: &PcbBoard, token: &str) -> Result<PcbLayer, PlanRefusal> {
        let operands =
            OperandValues::from([("layer".to_string(), OperandValue::Text(token.to_string()))]);
        board_layer(board, &operands)
    }

    /// #4120: the `add_board_*` pad, string, arc and dimension commands refuse a name that
    /// is no layer in the catalog text `set_active_layer` uses, naming every
    /// layer of the board, not its copper alone; copper the board lacks
    /// keeps the copper refusal.
    #[test]
    fn a_name_that_is_no_layer_is_refused_naming_the_boards_layers() {
        let b = board(&["TopCopper", "BottomCopper", "TopSilkscreen"]);
        let silk = parse_pcb_layer("TopSilkscreen").expect("a layer name");
        assert!(matches!(layer_of(&b, "TopSilkscreen"), Ok(l) if l == silk));
        for (name, id, said) in [
            (
                "Nowhere",
                ids::PCB_BOARD_LAYER,
                "Nowhere is not a layer of this board; \
                 its layers are TopCopper, BottomCopper, TopSilkscreen",
            ),
            (
                "Inner1Copper",
                ids::PCB_ROUTE_ORDER_LAYER,
                "Inner1Copper is not a copper layer of this board; \
                 its copper layers are TopCopper, BottomCopper",
            ),
        ] {
            let Err(PlanRefusal::Named(why)) = layer_of(&b, name) else {
                panic!("{name}: not a catalog refusal");
            };
            assert_eq!(why.id(), Some(id), "{name}");
            assert_eq!(why.render_en_us(), said, "{name}");
        }
    }
}
