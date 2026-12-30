//! `add_bus_entry document=.. at=x,y [size=w,h]` (#4418): a bus entry as
//! the Bus Entry tool places it. Its bus end goes onto the nearest bus within
//! one grid step; off a bus it stays at `at`. A command measures that step
//! with the sheet's own grid, a click with the person's.

use signex_engine::Command;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    Bus, BusEntry, Point, SCHEMATIC_BUS_ENTRY_DEFAULT_SIZE, snap_to_bus,
};
use uuid::Uuid;

use super::added_objects::{Added, added_plan};
use super::edit_sheet::plan_on_edit_sheet;
use super::properties::coordinate;
use super::{CommandCall, CommandPlan, PlanRefusal, RunShown};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_add_bus_entry(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let at = self.coordinate_on_grid(sheet, "at", coordinate(operands, "at")?)?;
            let size = entry_size(operands)?;
            let engine =
                (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
            let id = (&call.ids).next_id();
            let reach = self.sheet_grid_mm(sheet);
            let command = bus_entry_command(id, &engine.document().buses, at, size, reach);
            let added = Added::one("bus_entry", id);
            added_plan(sheet, vec![command], RunShown::PLACED, added)
        })
    }
}

/// The entry `id` of `size`, its bus end on the nearest of `buses` within
/// `reach` mm of `at`, else at `at`.
pub(crate) fn bus_entry_command(
    id: Uuid,
    buses: &[Bus],
    at: Point,
    size: (f64, f64),
    reach: f64,
) -> Command {
    Command::PlaceBusEntry {
        bus_entry: BusEntry {
            uuid: id,
            position: snap_to_bus(buses, at, reach).unwrap_or(at),
            size,
        },
    }
}

/// The run of the entry from its bus end to its wire end; the tool's own
/// when not given. A turned or mirrored entry has a negative width or height.
fn entry_size(operands: &OperandValues) -> Result<(f64, f64), String> {
    if !operands.contains_key("size") {
        return Ok(SCHEMATIC_BUS_ENTRY_DEFAULT_SIZE);
    }
    let size = coordinate(operands, "size")?;
    if size.x == 0.0 || size.y == 0.0 {
        return Err(format!(
            "`size` is the width and height of a slanted entry, neither of them 0, got {},{}",
            size.x, size.y
        ));
    }
    Ok((size.x, size.y))
}
