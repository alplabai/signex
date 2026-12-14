//! Work the person has started in a symbol editor and not finished: no undo
//! step holds it, so putting the document back to a revision would drop it
//! or move it onto other content (#3933).

impl crate::app::SymbolDocument {
    /// What the person has under way, worded to follow "has", or `None`
    /// when nothing is. A half-placed canvas gesture is the canvas's own
    /// and drops itself when the tool changes (`tool_epoch`).
    pub(crate) fn unfinished_work(&self) -> Option<&'static str> {
        if self.draft.is_moving() {
            return Some("a drag under way");
        }
        if !self.gui.polygon_vertices.is_empty() {
            return Some("polygon vertices placed and not finished");
        }
        None
    }
}
