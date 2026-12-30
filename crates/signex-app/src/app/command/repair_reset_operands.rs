//! Reset All Layer Colours from operands, so a CLI run or an agent can do
//! what the menu row does on a board it names. It runs the same commit as
//! the menu row: one undo step, nothing when there is nothing to change.

use super::CommandArgs;
use super::board_view_operands::named_board_read_only;
use super::layer_strip_operands::on_named_board;
use crate::app::{PcbViewMsg, Signex};

use super::Ran;

/// `reset_layer_colors document=..`: every layer the board palette colour
/// again, as the layer tab's row does.
pub(super) fn reset_layer_colors(app: &mut Signex, args: &CommandArgs) -> Ran {
    if let Some(refused) = named_board_read_only(app, args) {
        return refused;
    }
    on_named_board(app, args, Ok(PcbViewMsg::LayerColoursReset))
}
