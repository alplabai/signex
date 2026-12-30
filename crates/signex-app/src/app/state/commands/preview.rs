//! `clear_preview document=..`: take the pending ghost off the named sheet.
//! No edit: the sheet, its history and its revision stay
//! (`docs/AGENT_EDITS.md`, "Previews").

use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_clear_preview(
        &self,
        call: &CommandCall,
        _: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let sheet = named(call)?.sheet("`clear_preview`")?;
        Ok(CommandPlan::ClearPreview(sheet.to_path_buf()))
    }
}
