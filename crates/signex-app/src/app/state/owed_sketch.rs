//! A footprint's owed sketch solve, taken back when the owed work is denied
//! on re-admission (ADR-0008 D9).

use std::path::Path;

use super::DocumentState;
use crate::library::editor::footprint::sketch_solve_task::{SketchSolveRequest, claim_pending};
use crate::library::editor::footprint::updates::take_back_owed;

impl DocumentState {
    /// Take the sketch batch the footprint at `path` owes a solve for back to
    /// its last finished state, as a rejected solve is (ADR-0003 D3), and
    /// claim the solve of the sketch it restored. `None`: nothing to solve.
    pub(crate) fn roll_back_owed_sketch(&mut self, path: &Path) -> Option<SketchSolveRequest> {
        let editor = self.footprint_editors.get_mut(path)?;
        if !take_back_owed(editor) {
            return None;
        }
        editor.gui.canvas_cache.clear();
        claim_pending(editor)
    }
}
