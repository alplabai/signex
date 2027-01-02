//! `set_footprint_text document=<board> designator=<ref> text=text<N>
//! field=<field> value=<v>` (#4582): a face field or the own mirror of a
//! footprint's free text, its N-th drawing (`J5 text 3`, as the glyph
//! notes name it), with the words `set_board_string` takes, as one undo
//! step; answered with the text's face and mirror.

use serde_json::{Value, json};
use signex_engine::pcb::free_text_edit::free_text_command;
use signex_engine::pcb::placement;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::board_strings::{field_label, string_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// The drawing number `text=text<N>` names, counted from 1; None for any
/// other word.
pub(super) fn free_text_number(which: &str) -> Option<usize> {
    let number = which.trim().strip_prefix("text")?.parse::<usize>().ok()?;
    (number >= 1).then_some(number)
}

impl DocumentState {
    /// Nothing is run when the text already reads so.
    pub(super) fn plan_set_free_text(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        number: usize,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let (Some(typed), Some(field), Some(value)) = (
            text(operands, "designator"),
            text(operands, "field"),
            text(operands, "value"),
        ) else {
            let reason = "needs the operands `designator`, `field` and `value`";
            return Err(reason.to_string().into());
        };
        // `-QAC1`, as the designator is shown, names the stored `QAC1` (#1416).
        let designator = self.stored_reference_for(&path, typed);
        let footprint = placement::by_designator(board, designator)?;
        let edit = string_edit(field, value)?;
        let command = free_text_command(board, footprint, number - 1, &edit)
            .map_err(|refusal| refusal.to_string())?;
        let designator = designator.trim().to_string();
        let answer = BoardAnswer::read(move |path, engine, changed| {
            let mut answer = free_text_answer(engine.board(), footprint, number, &designator);
            answer["document"] = json!(path.display().to_string());
            answer["changed"] = json!(changed);
            answer
        });
        labelled_edit(&path, board, command, field_label(field.trim()), answer)
    }
}

/// The free text as an answer carries it, with the footprint's
/// `designator`; `mirrored` is its own mirror, null following the side.
fn free_text_answer(board: &PcbBoard, footprint: Uuid, number: usize, designator: &str) -> Value {
    let graphic = (board.footprints.iter())
        .find(|fp| fp.uuid == footprint)
        .and_then(|fp| fp.graphics.get(number - 1));
    let Some(graphic) = graphic else {
        return json!({ "designator": designator });
    };
    let style = &graphic.text_style;
    json!({
        "text": format!("text{number}"),
        "value": graphic.text,
        "layer": graphic.layer,
        "face": serde_json::to_value(&style.face).unwrap_or(Value::Null),
        "mirrored": style.mirrored,
        "designator": designator,
    })
}
