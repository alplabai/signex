//! Work the person has started in a footprint editor and not finished: no
//! undo step holds it, so putting the document back to a revision would
//! drop it or leave it naming what is gone (#3933).

use super::{FootprintEditorState, PlaceArcPending, ToolPending};

impl FootprintEditorState {
    /// What the person has under way, worded to follow "has", or `None`
    /// when nothing is.
    pub fn unfinished_work(&self) -> Option<&'static str> {
        // A value typed on the drawing closes unwritten once its target is
        // gone (`commit_value`).
        if !self.numeric_buffers.is_empty() || self.sketch_overlay.value_edit.is_some() {
            return Some("text typed and not entered");
        }
        if self.placement_input.is_some() || !self.placement_input_others.is_empty() {
            return Some("a placement dialog open");
        }
        // Both act on the selection, which a restore recalls from its step.
        if self.move_by_modal.is_some() || self.align_modal.is_some() {
            return Some("a Move or Align dialog open");
        }
        // The answer would apply the held edit as a step nobody saw.
        if self.pad_scope.is_some() || self.custom_shape_change.is_some() {
            return Some("a pad edit waiting for an answer");
        }
        // The Line tool keeps its step after every segment.
        if !matches!(self.tool_pending, ToolPending::Idle) {
            return Some("a sketch tool step under way (press Esc to cancel it)");
        }
        // Place Track keeps its last point after every segment, as Line does.
        let arc = !matches!(self.place_arc_pending, PlaceArcPending::Idle);
        if arc || self.track_first.is_some() || !self.place_polygon_vertices.is_empty() {
            return Some("a track, arc or polygon being placed (press Esc to end it)");
        }
        None
    }
}
