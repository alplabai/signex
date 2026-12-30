//! A via asked for in full (#2470), planned: the board's via at its point,
//! what a click with an empty form places, then its net, size and span.

use signex_engine::pcb::draw;
use signex_engine::pcb::primitive_edit::{ViaEdit, edit_vias};
use signex_engine::pcb::{BoardCommand, BoardItem};
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_stack::board_copper_layers;

use super::operands::tool_refusal;
use super::order::NewId;

/// The Via tool's name: its undo step's, and the start of its refusals.
pub(super) const VIA_TOOL: MessageId = ids::PCB_TOOL_VIA;

/// A via named in full.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViaOrder {
    /// Board point in model mm.
    pub(crate) at: Point,
    pub(crate) net: Option<u32>,
    pub(crate) span: Option<(CopperLayer, CopperLayer)>,
    pub(crate) diameter_mm: Option<f64>,
    pub(crate) drill_mm: Option<f64>,
    pub(crate) dry_run: bool,
}

/// The via `order` names.
pub(super) fn plan_via(
    board: &PcbBoard,
    order: &ViaOrder,
    new_id: NewId,
) -> Result<Via, Translatable> {
    let mut via = draw::new_via(board, new_id(), order.at);
    if let Some(net) = order.net {
        via.net = net;
    }
    if let Some(diameter) = order.diameter_mm {
        via.diameter = diameter;
    }
    match order.drill_mm {
        Some(drill) if drill > via.diameter => {
            let why = Translatable::new(ids::PCB_ROUTE_ORDER_DRILL)
                .arg("drill", drill.to_string())
                .arg("diameter", via.diameter.to_string());
            return Err(tool_refusal(VIA_TOOL, why));
        }
        Some(drill) => via.drill = drill,
        None => via.drill = via.drill.min(via.diameter),
    }
    if let Some((a, b)) = order.span {
        let copper = board_copper_layers(&board.layers);
        edit_vias(
            std::slice::from_mut(&mut via),
            &ViaEdit::Span(a, b),
            &copper,
        )
        .map_err(|error| {
            let why =
                Translatable::new(ids::PCB_ROUTE_ORDER_NOT_PLACED).arg("why", error.to_string());
            tool_refusal(VIA_TOOL, why)
        })?;
    }
    Ok(via)
}

pub(super) fn add_via(via: &Via) -> BoardCommand {
    BoardCommand::AddItems {
        items: vec![BoardItem::Via(via.clone())],
    }
}
