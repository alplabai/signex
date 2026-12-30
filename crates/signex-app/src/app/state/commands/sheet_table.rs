//! `add_sheet_table document=.. at=x,y` (#4418): the typed table the Table
//! tool places, three empty columns by three rows, its top-left corner at
//! `at`. Refused for an agent: no command fills its cells yet.

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{Point, SchDrawing, SchTable};
use uuid::Uuid;

use super::added_objects::{Added, added_plan};
use super::edit_sheet::plan_on_edit_sheet;
use super::{CommandCall, CommandPlan, PlanRefusal, RunShown};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// Why an agent may not run it (Hakan, 2026-12-30).
pub(crate) const EMPTY_TABLE: &str = "it adds an empty table, and no command fills its cells yet";

impl DocumentState {
    pub(super) fn plan_add_sheet_table(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let at = self.grid_point(call, sheet, operands, "at")?;
            let id = (&call.ids).next_id();
            let commands = vec![table_command(id, at)];
            added_plan(sheet, commands, RunShown::PLACED, Added::one("table", id))
        })
    }
}

/// The command that places the empty table `id` with its corner at `at`.
pub(crate) fn table_command(id: Uuid, at: Point) -> Command {
    Command::PlaceSchDrawing {
        drawing: SchDrawing::Table(SchTable::new_typed(id, at)),
    }
}
