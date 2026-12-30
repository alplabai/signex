//! `slice_board_pours document=<board> layer=<copper> start=x,y end=x,y`
//! (#4418): the edit of the Slice Pour tool on a named board. Both cut with
//! `signex_engine::pcb::pour_edit::slice_pours`, as one undo step. The answer
//! names the locked pours the line crosses too, which stay whole.

use serde_json::Value;
use signex_commands::reply::{BoardPourSliceReply, reply_data};
use signex_engine::pcb::pour_edit::{locked_pours_on_slice, slice_pours};
use signex_engine::pcb::{BoardCommand, BoardItem};
use signex_i18n_ids::ids;
use signex_types::format::pcb_layer_token;
use signex_types::object_id::IdSource as _;
use signex_types::pcb_layer::PcbLayer;

use super::board::{BoardAnswer, labelled_edit};
use super::board_layers::board_copper_layer;
use super::board_operands::{board_point, missing};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    pub(super) fn plan_slice_board_pours(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let token = text(operands, "layer").ok_or_else(|| missing("layer"))?;
        let layer = board_copper_layer(board, token).map_err(PlanRefusal::Named)?;
        let start = board_point(board, operands, "start")?;
        let end = board_point(board, operands, "end")?;
        if start == end {
            let reason = "`start` and `end` are the same point, which is no line to slice along";
            return Err(reason.to_string().into());
        }
        let layer_name = pcb_layer_token(PcbLayer::Copper(layer));
        let locked: Vec<String> = locked_pours_on_slice(board, layer, start, end)
            .iter()
            .map(ToString::to_string)
            .collect();
        let commands = slice_pours(board, layer, start, end, || (&call.ids).next_id());
        if commands.is_empty() {
            return Err(nothing_cut(&layer_name, &locked).into());
        }
        let (cut, added) = pieces(&commands);
        let reply = BoardPourSliceReply {
            document: path.display().to_string(),
            layer: layer_name,
            cut,
            added,
            locked,
            revision: 0,
        };
        let answer = BoardAnswer::read(move |_, engine, _| {
            let revision = engine.revision();
            reply_data(&BoardPourSliceReply { revision, ..reply }).unwrap_or(Value::Null)
        });
        labelled_edit(&path, board, commands, ids::PCB_TOOL_SLICE_POUR, answer)
    }
}

fn nothing_cut(layer: &str, locked: &[String]) -> String {
    if locked.is_empty() {
        return format!("the line cuts no polygon pour on {layer} in two");
    }
    format!(
        "the line cuts only locked polygon pours on {layer}; unlock them first: {}",
        locked.join(", ")
    )
}

/// The ids of the pours the commands of a slice cut, and of the pours they add.
fn pieces(commands: &[BoardCommand]) -> (Vec<String>, Vec<String>) {
    let ids = |items: &[BoardItem]| -> Vec<String> {
        items
            .iter()
            .filter_map(|item| match item {
                BoardItem::Zone(pour) => Some(pour.uuid.to_string()),
                _ => None,
            })
            .collect()
    };
    let (mut cut, mut added) = (Vec::new(), Vec::new());
    for command in commands {
        match command {
            BoardCommand::ReplaceItems { items } => cut.extend(ids(items)),
            BoardCommand::AddItems { items } => added.extend(ids(items)),
            _ => {}
        }
    }
    (cut, added)
}
