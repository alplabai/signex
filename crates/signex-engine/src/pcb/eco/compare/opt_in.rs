//! Removal from the schematic is opt-in per row (Caner, 2026-12-03, #3509):
//! a row whose Update schematic deletes a part offers that direction only
//! once the person ticks "Remove from schematic" on it. No default, "Set
//! shown rows" or Compare again removes a part on its own; a command-line
//! Apply that names the row with `update_schematic` is that row's opt-in
//! (`choose.rs`).

use super::{CompareAction, CompareReport, CompareRow, CompareRowId, Direction, rows};

impl CompareRow {
    /// Update schematic on this row deletes a part from the schematic.
    pub fn removes_from_schematic(&self) -> bool {
        self.schematic_action == Some(CompareAction::RemoveFromSchematic)
    }

    /// The row deletes a part from the schematic and is not opted in.
    pub fn needs_opt_in(&self) -> bool {
        self.removes_from_schematic() && !self.removal_opted_in
    }
}

impl CompareReport {
    /// Tick or untick "Remove from schematic" on the row `id`; a row that
    /// removes nothing from the schematic is left alone. Unticking a row set
    /// to Update schematic skips it. Returns whether a footprint row's tick
    /// changed, as [`Self::set_direction`] does.
    pub fn set_removal_opt_in(&mut self, id: &CompareRowId, on: bool) -> bool {
        let Some(index) = self.rows.iter().position(|r| &r.id() == id) else {
            return false;
        };
        let row = &mut self.rows[index];
        if !row.removes_from_schematic() || row.removal_opted_in == on {
            return false;
        }
        row.removal_opted_in = on;
        if on || row.direction != Direction::UpdateSchematic {
            return false;
        }
        let footprint_changed = self.set_direction_unfolded(index, Direction::Skip);
        rows::tick_folded(&mut self.eco);
        footprint_changed
    }
}
