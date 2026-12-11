//! The canvas's bounding box, which Fit and the background read.

use super::*;

impl SymbolCanvas<'_> {
    /// Bounding box around every visible symbol entity; see
    /// [`state::symbol_bbox`](crate::library::editor::symbol::state::symbol_bbox).
    pub(crate) fn bbox(&self) -> (f64, f64, f64, f64) {
        crate::library::editor::symbol::state::symbol_bbox(self.symbol)
    }
}
