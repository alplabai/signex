//! Remove Unused Pad Shapes and Restore Pad Shapes from their operands
//! (#3499): the scope by `ids`, `nets` and `kinds`, as one undo step on the
//! board `document` names, answered with the report's per-layer counts.

use std::collections::BTreeSet;

use signex_engine::pcb::board_tools::{
    PadShapeKinds, PadShapeScope, remove_unused_pad_shapes, restore_pad_shapes,
};
use signex_i18n_ids::Translatable;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::board_layers::board_copper_layer;
use super::board_outline::tools_board;
use super::board_tools::plan_tool;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, text};

impl DocumentState {
    /// `remove_unused_pad_shapes document=.. ids=? nets=? kinds=?
    /// include_outer=?`.
    pub(super) fn plan_remove_unused_pad_shapes(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let scope = scope(board, operands)?;
        let include_outer = flag(operands, "include_outer").unwrap_or(false);
        plan_tool(path, remove_unused_pad_shapes(board, &scope, include_outer))
    }

    /// `restore_pad_shapes document=.. ids=? nets=? kinds=? layers=?`.
    pub(super) fn plan_restore_pad_shapes(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let scope = scope(board, operands)?;
        let layers = layers(board, operands).map_err(PlanRefusal::Named)?;
        plan_tool(path, restore_pad_shapes(board, &scope, layers.as_deref()))
    }
}

/// The comma-separated parts of `text`, trimmed, empty ones skipped.
fn parts(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim).filter(|p| !p.is_empty())
}

fn scope(board: &PcbBoard, operands: &OperandValues) -> Result<PadShapeScope, String> {
    let ids: Option<BTreeSet<Uuid>> = match operands.get("ids") {
        Some(OperandValue::Targets(ids)) => Some(ids.iter().copied().collect()),
        _ => None,
    };
    let unknown = (ids.iter().flatten()).find(|id| !names_ring_item(board, **id));
    if let Some(unknown) = unknown {
        return Err(format!(
            "{unknown} is not a via, a pad or a footprint of the board"
        ));
    }
    let nets = (text(operands, "nets"))
        .map(|names| net_numbers(board, names))
        .transpose()?;
    let kinds = match text(operands, "kinds").map(str::trim) {
        None | Some("" | "both") => PadShapeKinds::Both,
        Some("vias") => PadShapeKinds::Vias,
        Some("pads") => PadShapeKinds::Pads,
        Some(other) => return Err(format!("`kinds` is vias, pads or both, not {other}")),
    };
    Ok(PadShapeScope { ids, nets, kinds })
}

/// The nets of `board` that `names` lists.
fn net_numbers(board: &PcbBoard, names: &str) -> Result<BTreeSet<u32>, String> {
    parts(names)
        .map(|name| {
            (board.nets.iter().find(|n| n.name == name))
                .map(|net| net.number)
                .ok_or_else(|| format!("the net {name} is not on the board"))
        })
        .collect()
}

fn names_ring_item(board: &PcbBoard, id: Uuid) -> bool {
    board.vias.iter().any(|v| v.uuid == id)
        || board.free.pads.iter().any(|p| p.uuid == id)
        || board
            .footprints
            .iter()
            .any(|f| f.uuid == id || f.pads.iter().any(|p| p.uuid == id))
}

/// The copper layers of `board` that `layers` names, by token; `None` when
/// left out. A name the board has no copper layer of is refused with the
/// ones it has (#4120).
fn layers(
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<Option<Vec<CopperLayer>>, Translatable> {
    text(operands, "layers")
        .map(|tokens| {
            parts(tokens)
                .map(|token| board_copper_layer(board, token))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
}
