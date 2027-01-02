//! The sheet a schematic command edits: the one `document` names, else the
//! one the shell filled in. The core picks none.

use std::path::Path;

use super::{CommandCall, CommandPlan, PlanRefusal, SheetPlan, named};
use crate::app::core::operand_value::OperandValues;

/// What `plan` answers for the sheet the call edits. A refusal of its own is
/// said only when the sheet takes an edit.
pub(super) fn plan_on_edit_sheet(
    call: &CommandCall,
    operands: &OperandValues,
    plan: impl FnOnce(&Path) -> Result<SheetPlan, PlanRefusal>,
) -> Result<CommandPlan, PlanRefusal> {
    plan_as_on_edit_sheet(call, operands, |sheet| plan(sheet).map(CommandPlan::Sheet))
}

/// [`plan_on_edit_sheet`] for a command whose plan may be of another kind.
pub(super) fn plan_as_on_edit_sheet(
    call: &CommandCall,
    operands: &OperandValues,
    plan: impl FnOnce(&Path) -> Result<CommandPlan, PlanRefusal>,
) -> Result<CommandPlan, PlanRefusal> {
    let sheet = match operands.get("document") {
        Some(_) => named(call)?.sheet("a placement")?,
        None => {
            (call.implied_sheet.as_deref()).ok_or_else(|| "no schematic is open".to_string())?
        }
    };
    plan(sheet).map_err(|reason| PlanRefusal::OnSheet {
        sheet: sheet.to_path_buf(),
        reason: Box::new(reason),
    })
}
