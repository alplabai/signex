//! `reset_board_origin document=..`: the board origin to the bottom-left of
//! the outline (of the board area without one). The Edit ▸ Origin rows move
//! the origin with the same functions (`handlers/pcb_origin.rs`).

use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::ids;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_options::BoardOptions;
use signex_types::pcb_origin::BoardOrigin;

use super::board::is_read_only;
use super::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_reset_board_origin(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.output_board(call, operands)?;
        let at = reset_origin_of(board)?;
        let mut options = board.options.clone();
        let command = move_origin(&mut options, at).then(|| BoardCommand::SetBoardOptions {
            options: Box::new(options),
        });
        let answer = json!({
            "document": path.display().to_string(),
            "origin": [at.x, at.y],
        });
        Ok(CommandPlan::Board(BoardPlan {
            board: path,
            commands: command.into_iter().collect(),
            label: Some(ids::PCB_BOARD_OPTIONS_UNDO),
            refused_as: Some(ids::PCB_BOARD_OPTIONS_REFUSED),
            logs_refusal: true,
            notices: Vec::new(),
            answer: BoardAnswer::Planned(answer),
        }))
    }
}

/// Where Reset puts the origin of `board`; a read-only board refuses.
pub(crate) fn reset_origin_of(board: &PcbBoard) -> Result<Point, String> {
    if is_read_only(board) {
        return Err("the board opens read-only".to_string());
    }
    Ok(BoardOrigin::of_new_board(&board.outline).at)
}

/// Put the origin of `options` at `at`; whether it moved.
pub(crate) fn move_origin(options: &mut BoardOptions, at: Point) -> bool {
    let origin = BoardOrigin::new(at);
    let moved = options.origin != origin;
    options.origin = origin;
    moved
}
