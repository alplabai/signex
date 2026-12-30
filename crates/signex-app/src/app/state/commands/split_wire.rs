//! `split_wire document=.. id=<wire> at=x,y` (#4418): one wire cut in two
//! at a point of it, as a click of the Break Wire tool cuts the wire under
//! it. The first half keeps the wire's id; the answer names the second.

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::Point;
use uuid::Uuid;

use super::added_objects::{Added, added_plan};
use super::edit_sheet::plan_on_edit_sheet;
use super::properties::object_id;
use super::{CommandCall, CommandPlan, PlanRefusal, RunShown};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::placement_checks::sheet_after;

impl DocumentState {
    pub(super) fn plan_split_wire(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let wire = object_id(operands)?;
            let at = self.grid_point(call, sheet, operands, "at")?;
            let engine =
                (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
            let before = engine.document();
            if !before.wires.iter().any(|w| w.uuid == wire) {
                return Err(format!("no wire {wire} on this sheet").into());
            }
            let new_wire = (&call.ids).next_id();
            let command = split_command(wire, at, new_wire);
            if let Some(locked) = engine.lock_refusal(&command) {
                return Err(locked.into());
            }
            // A point off the wire's inside changes nothing in the engine.
            let after = sheet_after(before, std::slice::from_ref(&command))?;
            if after.wires.len() == before.wires.len() {
                return Err(format!(
                    "`at` {},{} is not on the wire {wire}, away from its ends; nothing was split",
                    at.x, at.y
                )
                .into());
            }
            let added = Added::one("wire", new_wire);
            added_plan(sheet, vec![command], RunShown::COMMAND, added)
        })
    }
}

/// The command that cuts `wire` at `at`; the second half is `new_wire`.
pub(crate) fn split_command(wire: Uuid, at: Point, new_wire: Uuid) -> Command {
    Command::BreakWire { wire, at, new_wire }
}
