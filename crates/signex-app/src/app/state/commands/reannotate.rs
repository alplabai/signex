//! `reannotate_board document=.. [order=..] [bottom=..] [dry_run=..]`
//! (#2470): Positional Re-Annotate of the named board without the dialog.
//! The numbering, the renames and the line for Messages are the dialog's, so
//! one call is one undo step as its Execute is. The answer lists every rename
//! and every part kept as it was.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::designators::{
    BottomSideOrder, KeptReason, ReannotateOptions, ReannotateOrder, ReannotatePlan,
    plan_reannotate,
};
use signex_engine::pcb::{BoardCommand, BoardCommandError};
use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::PcbBoard;

use super::board::{is_read_only, refused_under};
use super::{BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, text};

impl DocumentState {
    pub(super) fn plan_reannotate_board(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, name, board) = self
            .numbered_board(call, operands)
            .map_err(command_refused)?;
        let options = reannotate_options(operands).map_err(command_refused)?;
        if is_read_only(board) {
            let reason = format!("{name} was written by a newer Signex and is read-only here");
            return Err(command_refused(reason));
        }
        let plan = plan_reannotate(board, options);
        let applies = flag(operands, "dry_run") != Some(true) && !plan.renames.is_empty();
        let (commands, notices) = if applies {
            let (commands, done) = rename_step(board, name, &plan).map_err(|error| {
                let id = ids::PCB_REANNOTATE_COMMAND_NOTHING_RENAMED;
                refused_under(id, error.to_string().into())
            })?;
            (commands, vec![done])
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(CommandPlan::Board(BoardPlan {
            board: path.to_path_buf(),
            commands,
            label: Some(ids::PCB_REANNOTATE_TITLE),
            refused_as: Some(ids::PCB_REANNOTATE_COMMAND_NOTHING_RENAMED),
            logs_refusal: false,
            notices,
            answer: BoardAnswer::Planned(renames_answer(path, &plan, applies)),
        }))
    }

    /// The open board the call names, with its path and its name.
    fn numbered_board<'a>(
        &'a self,
        call: &'a CommandCall,
        operands: &OperandValues,
    ) -> Result<(&'a Path, &'a str, &'a PcbBoard), String> {
        let Some(OperandValue::Document(_)) = operands.get("document") else {
            return Err("`reannotate_board` needs the operand `document`".to_string());
        };
        let entry = named(call)?;
        let path = match &entry.key {
            Some(DocumentKey::Pcb(path)) => Some(path.as_path()),
            None => None,
            Some(_) => {
                return Err(format!(
                    "`reannotate_board` numbers a board, and {} is a {}",
                    entry.name,
                    entry.kind.as_str()
                ));
            }
        };
        path.and_then(|path| Some((path, entry.name.as_str(), self.pcb_board(path)?)))
            .ok_or_else(|| format!("{} is not open; open it first", entry.name))
    }
}

/// The commands that make `plan`'s renames on `board`, and the line that says
/// so once they ran; the board is called `name` in it.
pub(crate) fn rename_step(
    board: &PcbBoard,
    name: &str,
    plan: &ReannotatePlan,
) -> Result<(Vec<BoardCommand>, Notice), BoardCommandError> {
    let done = Translatable::new(ids::PCB_REANNOTATE_DONE)
        .arg("count", plan.renames.len())
        .arg("board", name);
    Ok((plan.commands(board)?, Notice::new(NoticeLevel::Info, done)))
}

fn command_refused(why: String) -> PlanRefusal {
    refused_under(ids::PCB_REANNOTATE_COMMAND_REFUSED, why.into())
}

/// The options `order` and `bottom` name; the dialog's defaults when left out.
fn reannotate_options(operands: &OperandValues) -> Result<ReannotateOptions, String> {
    let order = match text(operands, "order").map(str::trim) {
        None | Some("x_then_y") => ReannotateOrder::XThenY,
        Some("y_then_x") => ReannotateOrder::YThenX,
        Some(other) => {
            return Err(format!(
                "`order` is `x_then_y` or `y_then_x`, not `{other}`"
            ));
        }
    };
    let bottom = match text(operands, "bottom").map(str::trim) {
        None | Some("after_top") => BottomSideOrder::AfterTop,
        Some("with_top") => BottomSideOrder::WithTop,
        Some(other) => {
            return Err(format!(
                "`bottom` is `after_top` or `with_top`, not `{other}`"
            ));
        }
    };
    Ok(ReannotateOptions { order, bottom })
}

fn kept_reason(reason: KeptReason) -> &'static str {
    match reason {
        KeptReason::Locked => "locked",
        KeptReason::NoPrefix => "no_prefix",
        KeptReason::Unlinked => "unlinked",
    }
}

/// The answer: each rename (`footprint`, `old`, `new`) in numbering order,
/// each part kept with why, and how many were already in order.
fn renames_answer(board: &Path, plan: &ReannotatePlan, applied: bool) -> Value {
    let renames: Vec<Value> = plan
        .renames
        .iter()
        .map(|rename| {
            json!({
                "footprint": rename.footprint.to_string(),
                "old": rename.from,
                "new": rename.to,
            })
        })
        .collect();
    let kept: Vec<Value> = plan
        .kept
        .iter()
        .map(|kept| {
            json!({
                "footprint": kept.footprint.to_string(),
                "designator": kept.reference,
                "reason": kept_reason(kept.reason),
            })
        })
        .collect();
    json!({
        "board": board.display().to_string(),
        "applied": applied,
        "renames": renames,
        "kept": kept,
        "unchanged": plan.unchanged,
    })
}
