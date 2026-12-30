//! The hierarchy edits that run in the core (#2326): `set_sheet_symbol_size
//! id=.. size=w,h [document=..]` (#2418). The Properties Size rows plan the
//! same engine command here. Rules: docs/CLI.md, "Editing placed objects".

use signex_engine::Command;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::properties::{ObjectEdit, coordinate};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_set_sheet_symbol_size(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |_, item| {
            let size = coordinate(operands, "size")?;
            Ok(ObjectEdit {
                command: sheet_symbol_size_command(item, (size.x, size.y))?,
                adds: Vec::new(),
            })
        })
    }
}

/// The command that gives the sheet symbol `item` the size `(width, height)`
/// in mm, its top-left corner kept.
pub(crate) fn sheet_symbol_size_command(
    item: SelectedItem,
    size: (f64, f64),
) -> Result<Command, String> {
    if item.kind != SelectedKind::ChildSheet {
        return Err("only a sheet symbol has a size to set".to_string());
    }
    Ok(Command::ResizeChildSheet {
        sheet_id: item.uuid,
        size,
    })
}
