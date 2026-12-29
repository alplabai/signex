//! The sheet a schematic command edits: the one `document` names, else the
//! one edits go to.

use std::path::Path;

use super::{CommandCall, CommandPlan, PlanRefusal, SheetPlan, named};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// What `plan` answers for the sheet the call edits. A refusal of its own is
/// said only when the sheet takes an edit.
pub(super) fn plan_on_edit_sheet(
    state: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    plan: impl FnOnce(&Path) -> Result<SheetPlan, PlanRefusal>,
) -> Result<CommandPlan, PlanRefusal> {
    let sheet = match operands.get("document") {
        Some(_) => named(call)?.sheet("a placement")?,
        None => (state.edit_path()).ok_or_else(|| "no schematic is open".to_string())?,
    };
    plan(sheet)
        .map(CommandPlan::Sheet)
        .map_err(|reason| PlanRefusal::OnSheet {
            sheet: sheet.to_path_buf(),
            reason: Box::new(reason),
        })
}
