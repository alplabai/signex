//! `set_layer_stack document=.. stack=<json>` (#2401): the whole layer stack
//! of a named board, as the Layer Stack manager stores it, in one undo step;
//! and a board's layers as the refusals of the board commands list them: the
//! copper commands name its copper, the others every layer it has.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::{Translatable, ids};
use signex_renderer::pcb::board_layers;
use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_stack::{LayerStack, StackLayer, board_copper_layers};

use super::board::{BoardAnswer, labelled_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    pub(super) fn plan_set_layer_stack(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_layer_stack`")?;
        let raw = text(operands, "stack")
            .ok_or_else(|| "`set_layer_stack` needs the operand `stack`".to_string())?;
        let stack = Box::new(typed_stack(raw)?);
        let command = BoardCommand::SetLayerStack { stack };
        let answer = BoardAnswer::read(|path, engine, _| stack_answer(path, engine.board()));
        labelled_edit(path, board, [command], ids::PCB_STACK_EDIT, answer)
    }
}

/// The board's copper layer names as a command takes them, in stack order,
/// comma separated: `TopCopper, BottomCopper`.
pub(crate) fn board_copper_names(board: &PcbBoard) -> String {
    (board_copper_layers(&board.layers).into_iter())
        .map(|layer| pcb_layer_token(PcbLayer::Copper(layer)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The copper layer of `board` that `token` names; refused through the
/// catalog (`pcb-route-order-layer`), naming the board's copper layers.
pub(crate) fn board_copper_layer(
    board: &PcbBoard,
    token: &str,
) -> Result<CopperLayer, Translatable> {
    parse_pcb_layer(token.trim())
        .and_then(PcbLayer::copper)
        .filter(|layer| board_copper_layers(&board.layers).contains(layer))
        .ok_or_else(|| {
            Translatable::new(ids::PCB_ROUTE_ORDER_LAYER)
                .arg("layer", token.trim().to_string())
                .arg("layers", board_copper_names(board))
        })
}

/// The layers of `board` as a command names them, in its own order (the
/// layer tabs'), comma separated: `TopCopper, BottomCopper, TopSilkscreen`.
fn board_layer_names(board: &PcbBoard) -> String {
    (board_layers(&board.layers).into_iter())
        .map(pcb_layer_token)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The refusal of `token` as a layer of `board`, through the catalog
/// (`pcb-board-layer`), naming every layer the board has (#4120).
pub(crate) fn board_layer_refusal(board: &PcbBoard, token: &str) -> Translatable {
    Translatable::new(ids::PCB_BOARD_LAYER)
        .arg("layer", token.trim().to_string())
        .arg("layers", board_layer_names(board))
}

/// The layer of `board` that `token` names, copper or not; refused with
/// [`board_layer_refusal`] when the name is no layer or one the board does
/// not have.
pub(crate) fn board_layer_named(board: &PcbBoard, token: &str) -> Result<PcbLayer, Translatable> {
    parse_pcb_layer(token.trim())
        .filter(|layer| board_layers(&board.layers).contains(layer))
        .ok_or_else(|| board_layer_refusal(board, token))
}

/// The stack `raw` holds as JSON: a whole one, or its layers alone.
fn typed_stack(raw: &str) -> Result<LayerStack, String> {
    serde_json::from_str::<LayerStack>(raw)
        .or_else(|_| {
            serde_json::from_str::<Vec<StackLayer>>(raw).map(|layers| LayerStack {
                layers,
                ..LayerStack::default()
            })
        })
        .map_err(|error| format!("`stack` is not a layer stack: {error}"))
}

/// The stack the board holds, with its totals.
fn stack_answer(path: &Path, board: &PcbBoard) -> Value {
    let stored = board.stackup.clone().unwrap_or_default();
    let copper: Vec<String> = stored.copper().map(|l| l.layer.clone()).collect();
    let thickness = stored.total_thickness_mm();
    json!({
        "document": path,
        "total_thickness_mm": thickness,
        "copper_layers": copper,
        "summary": format!("{} copper layers, {thickness} mm", copper.len()),
        "stack": stored,
    })
}
