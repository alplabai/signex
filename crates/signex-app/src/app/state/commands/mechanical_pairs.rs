//! `set_mechanical_pair` (#4331): pair two mechanical layers of a named
//! board, or clear a layer's pair, as one board undo step
//! (`signex_engine::pcb::mechanical_pairs`). The pairs are what a footprint's
//! graphics swap between when it changes side (`pcb_geom::flip_footprint`).
//! There is no panel for them yet; this command is their only surface.

use signex_commands::reply::{MechanicalPairPart, MechanicalPairsReply, reply_data};
use signex_engine::pcb::mechanical_pairs;
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{MechanicalLayer, PcbLayer};
use signex_types::pcb_mechanical_pairs::MechanicalPairs;

use super::board::{BoardAnswer, BoardPlan, refuse_read_only};
use super::board_rooms::text;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    /// `set_mechanical_pair document=<board> layer=<n> [partner=<n>]`: pair
    /// `layer` with `partner`, or without `partner` clear the pair `layer` is
    /// in. A layer already in another pair, or a pair of one layer, is refused
    /// with nothing changed. Answers the board's pairs as they are then, and
    /// the bottom parts left alone, which Messages names too.
    pub(super) fn plan_set_mechanical_pair(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let layer = layer_operand(operands, "layer")?
            .ok_or_else(|| "name the layer with `layer`".to_string())?;
        let partner = layer_operand(operands, "partner")?;
        refuse_read_only(board)?;
        let held = &board.options.mechanical_pairs;
        let pairs = match partner {
            Some(partner) => held.with_pair(layer, partner).map_err(|r| r.to_string())?,
            None => held.without(layer),
        };
        let left = parts_left(board, &pairs);
        let notices = left_notice(&left).into_iter().collect();
        let reply = MechanicalPairsReply::new(path.display().to_string(), &pairs)
            .with_bottom_parts_left(left);
        Ok(CommandPlan::Board(BoardPlan {
            commands: mechanical_pairs::set_mechanical_pairs(board, pairs),
            board: path,
            label: Some(ids::PCB_BOARD_OPTIONS_UNDO),
            refused_as: None,
            logs_refusal: false,
            notices,
            answer: BoardAnswer::Planned(reply_data(&reply)?),
        }))
    }
}

/// The mechanical layer the operand `name` gives, as a number (`13`) or a
/// layer name (`Mechanical13`); `None` when it is not given.
fn layer_operand(operands: &OperandValues, name: &str) -> Result<Option<MechanicalLayer>, String> {
    let Some(text) = text(operands, name) else {
        return Ok(None);
    };
    let by_number = text.parse::<u8>().ok().and_then(MechanicalLayer::new);
    let by_name = || match parse_pcb_layer(text) {
        Some(PcbLayer::Mechanical(layer)) => Some(layer),
        _ => None,
    };
    by_number.or_else(by_name).map(Some).ok_or_else(|| {
        let max = MechanicalLayer::MAX;
        format!("`{name}` is a mechanical layer, 1 to {max} or Mechanical1 to Mechanical{max}, not `{text}`")
    })
}

/// The bottom parts of `board` that setting `pairs` leaves on a layer
/// whose partner changed, as the answer names them.
fn parts_left(board: &PcbBoard, pairs: &MechanicalPairs) -> Vec<MechanicalPairPart> {
    (mechanical_pairs::bottom_parts_on_new_pairs(board, pairs).into_iter())
        .map(|footprint| MechanicalPairPart {
            id: footprint.uuid.to_string(),
            reference: footprint.reference.clone(),
        })
        .collect()
}

/// One Messages line naming the bottom parts a pair change left alone, so
/// the person sees them as the answer names them; none when there are none.
fn left_notice(left: &[MechanicalPairPart]) -> Option<Notice> {
    if left.is_empty() {
        return None;
    }
    let parts: Vec<&str> = left.iter().map(|part| part.reference.as_str()).collect();
    let line =
        Translatable::new(ids::PCB_BOARD_MECHANICAL_PAIRS_LEFT).arg("parts", parts.join(", "));
    Some(Notice::new(NoticeLevel::WordedWarning, line))
}
