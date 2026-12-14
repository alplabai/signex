//! Work the person has started in a footprint editor and not finished: no
//! undo step holds it, so putting the document back to a revision would
//! drop it or leave it naming what is gone (#3933).

use super::{FootprintEditorState, ToolPending};

impl FootprintEditorState {
    /// What the person has under way, worded to follow "has", or `None`
    /// when nothing is.
    pub fn unfinished_work(&self) -> Option<&'static str> {
        if !self.numeric_buffers.is_empty() {
            return Some("text typed and not entered");
        }
        if self.placement_input.is_some() || !self.placement_input_others.is_empty() {
            return Some("a placement dialog open");
        }
        if !matches!(self.tool_pending, ToolPending::Idle) {
            return Some("a sketch tool step under way");
        }
        if !self.place_polygon_vertices.is_empty() {
            return Some("polygon vertices placed and not finished");
        }
        None
    }
}
