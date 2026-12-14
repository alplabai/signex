//! Work the person has started in a symbol editor and not finished: no undo
//! step holds it, so putting the document back to a revision would drop it
//! or move it onto other content (#3933).

impl crate::app::SymbolDocument {
    /// What the person has under way, worded to follow "has", or `None`
    /// when nothing is. The canvas's half-placed gesture holds canvas
    /// coordinates, or a handle index used only once the drag's move run
    /// starts, so a restore cannot leave it naming anything gone.
    pub(crate) fn unfinished_work(&self) -> Option<&'static str> {
        if self.draft.is_moving() {
            return Some("a drag under way");
        }
        if !self.gui.polygon_vertices.is_empty() {
            return Some("polygon vertices placed and not finished");
        }
        // It moves the selection, which a restore clears.
        if self.gui.move_by.is_some() {
            return Some("a Move dialog open");
        }
        None
    }
}
