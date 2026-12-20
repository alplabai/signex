use super::super::*;

impl SchematicCanvas<'_> {
    /// Track Ctrl/Shift modifier state for multi-select.
    pub(in crate::canvas) fn update_modifiers_changed(
        &self,
        state: &mut CanvasState,
        mods: &iced::keyboard::Modifiers,
    ) -> Option<canvas::Action<Message>> {
        state.ctrl_held = mods.command();
        state.zoom_modifier = mods.command() || mods.control();
        state.shift_held = mods.shift();
        let alt_changed = state.alt_held != mods.alt();
        state.alt_held = mods.alt();
        // Alt flips the wire behaviour of a drag in flight: redo the ghost
        // now rather than at the next cursor move.
        if alt_changed && state.move_dragging {
            self.refresh_drag_ghost(state);
            // A cheap event, so the app rebuilds the view and the status bar
            // names the new behaviour without waiting for the mouse to move.
            return Some(canvas::Action::publish(Message::CanvasEvent(
                CanvasEvent::CursorMoved,
            )));
        }
        None
    }

    /// Escape: cancel any in-progress drag.
    pub(in crate::canvas) fn update_escape_pressed(
        &self,
        state: &mut CanvasState,
    ) -> Option<canvas::Action<Message>> {
        if state.bezier_drag.take().is_some()
            || state.image_drag.take().is_some()
            || state.timing_drag.take().is_some()
            || state.grip_drag.take().is_some()
        {
            return Some(canvas::Action::capture());
        }
        if state.is_floating() {
            state.clear_move();
            return Some(canvas::Action::capture());
        }
        if state.move_dragging || state.click_on_selected {
            state.wire_grip = None;
            state.move_dragging = false;
            state.click_on_selected = false;
            state.move_origin = None;
            state.move_current = None;
            return Some(canvas::Action::capture());
        }
        None
    }
}
