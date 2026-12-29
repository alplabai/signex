//! `autoplace_fields id=<part uuid> [document=..]` (#1667): the fields of a
//! part go where the autoplacer puts them, as one undo step. Answers whether
//! a field moved.

use serde_json::json;
use signex_engine::Command;
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadSheet, RunShown, SheetAnswer, SheetPlan,
    text,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_autoplace_fields(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let id = text(operands, "id")?;
            let id = Uuid::parse_str(id.trim())
                .map_err(|_| format!("`id` must be a part id (a uuid), got `{id}`"))?;
            let is_part = (self.engines.get(sheet))
                .is_some_and(|engine| engine.document().symbols.iter().any(|s| s.uuid == id));
            if !is_part {
                return Err(format!("no part {id} on this sheet").into());
            }
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands: vec![autoplace_command(vec![id])],
                answer: SheetAnswer::Read(ReadSheet(Box::new(
                    move |_, _, moved| json!({ "id": id.to_string(), "moved": moved }),
                ))),
                shown: RunShown::ONE_EDIT_OVERLAY_KEPT,
                asked: AskedAs::Operands,
                notices: Vec::new(),
            })
        })
    }
}

/// The command that autoplaces the fields of the parts `ids`, for the key and
/// for the operands.
pub(crate) fn autoplace_command(ids: Vec<Uuid>) -> Command {
    Command::AutoplaceFields { symbol_ids: ids }
}
