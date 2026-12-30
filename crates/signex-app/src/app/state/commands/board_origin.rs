//! `reset_board_origin document=..`: the board origin to the bottom-left of
//! the outline (of the board area without one); `move_board_origin
//! document=.. at=x,y`: to a point. Edit ▸ Origin ▸ Reset moves the origin
//! with the same functions, Set and Snap run `move_board_origin`
//! (`handlers/pcb_origin.rs`).

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_commands::reply::{BoardOriginReply, reply_data};
use signex_engine::pcb::BoardCommand;
use signex_i18n_ids::ids;
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_options::BoardOptions;
use signex_types::pcb_origin::BoardOrigin;

use super::board::is_read_only;
use super::board_operands::board_point;
use super::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    /// `move_board_origin document=<board> at=x,y`: `at` counts from the
    /// origin the board has now, as every board point. Nothing when the file
    /// would store the origin the board has.
    pub(super) fn plan_move_board_origin(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let at = board_point(board, operands, "at")?;
        let mut options = board.options.clone();
        let moves = !same_when_stored(options.origin.at, at) && move_origin(&mut options, at);
        let reply = BoardOriginReply {
            document: path.display().to_string(),
            origin: [options.origin.at.x, options.origin.at.y],
            changed: false,
        };
        let command = moves.then(|| BoardCommand::SetBoardOptions {
            options: Box::new(options),
        });
        Ok(origin_plan(path, command, reply_data(&reply)?))
    }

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
        Ok(origin_plan(path, command, answer))
    }
}

/// `command` as one step on the options of the board at `path`; a refused run
/// is a line in Messages too.
fn origin_plan(path: PathBuf, command: Option<BoardCommand>, answer: Value) -> CommandPlan {
    CommandPlan::Board(BoardPlan {
        board: path,
        commands: command.into_iter().collect(),
        label: Some(ids::PCB_BOARD_OPTIONS_UNDO),
        refused_as: Some(ids::PCB_BOARD_OPTIONS_REFUSED),
        logs_refusal: true,
        notices: Vec::new(),
        answer: BoardAnswer::Planned(answer),
    })
}

/// Whether the board file stores `a` and `b` as one point: a point read from
/// the origin and back may be off in its last bit.
fn same_when_stored(a: Point, b: Point) -> bool {
    mm_as_stored_nm(a.x) == mm_as_stored_nm(b.x) && mm_as_stored_nm(a.y) == mm_as_stored_nm(b.y)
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
