//! A footprint's owed sketch solve, taken back when the owed work is denied
//! on re-admission (ADR-0008 D9).

use std::path::Path;

use super::DocumentState;
use crate::library::editor::footprint::sketch_solve_task::roll_back_owed;

impl DocumentState {
    /// Take the sketch batch the footprint at `path` owes a solve for back to
    /// its last finished state through the editor's own seam, which solves
    /// the sketch it restored. `false`: it owed none.
    pub(crate) fn roll_back_owed_sketch(&mut self, path: &Path) -> bool {
        self.footprint_editors
            .get_mut(path)
            .is_some_and(roll_back_owed)
    }
}
