//! Input handling for the schematic canvas, split by concern:
//! camera (zoom/fit), pointer (buttons + motion), middle_zoom (middle-button
//! drag), keys (keyboard).
//!
//! Each file adds `impl CanvasSlot` methods that
//! `canvas::Program::update` dispatches to in the original event order.

mod camera;
mod keys;
mod middle_zoom;
mod pointer;

use super::*;

impl SchematicCanvas<'_> {
    /// Route one input event to its handler.
    pub(in crate::canvas) fn dispatch_event(
        &self,
        state: &mut CanvasState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        // Remember the bounds so menu zoom (no cursor) can find the view centre.
        self.viewport.set(bounds);
        if let Some(action) = self.end_middle_zoom_on(state, event, bounds, cursor) {
            return Some(action);
        }
        // Consume any pending fit-to-content before dispatching the event.
        if let Some(action) = self.update_pending_fit(bounds) {
            return Some(action);
        }

        let action = self.route_event(state, event, bounds, cursor);
        self.publish_move_behaviour(state);
        self.publish_move_off_sheet(state);
        // `cycle_wiring_mode` changed the mode mid-drag: redo the ghost at the
        // next event (the redraw after the key) instead of the next move.
        if self.is_moving(state)
            && self.keeps_wires(state)
            && !state.ghost.is_built_for(self.prefs.drag_wiring)
        {
            self.refresh_drag_ghost(state);
            // Only a rebuilt ghost redraws, so a plain-shift drag cannot loop.
            if state.ghost.is_built_for(self.prefs.drag_wiring) {
                return action.or_else(|| Some(canvas::Action::request_redraw()));
            }
        }
        action
    }

    /// Dispatch each input event to its handler, in the original order.
    fn route_event(
        &self,
        state: &mut CanvasState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let action = self.update_wheel_scrolled(
                    delta,
                    WheelKeys {
                        zoom: state.zoom_modifier,
                        shift: state.shift_held,
                    },
                    bounds,
                    cursor,
                );
                // A zoom changes the ghost's step (`ghost_delta`); without
                // this the drag shows the plain shift until the cursor moves.
                self.refresh_drag_ghost(state);
                action
            }
            Event::Mouse(mouse::Event::PinchGesture { delta }) => {
                let action = self.update_pinch_gesture(*delta, bounds, cursor);
                self.refresh_drag_ghost(state);
                action
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let action = self.update_left_pressed(state, bounds, cursor);
                // A press that drops a click-click float ends its ghost; a
                // press that starts one (selection not landed yet) or misses
                // the canvas keeps whatever ghost the live float has.
                if !self.is_moving(state) {
                    state.ghost.clear();
                }
                action
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let action = self.update_left_released(state);
                // A released drag ends the ghost and its once-per-drag notice.
                self.refresh_drag_ghost(state);
                action
            }
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
                self.update_modifiers_changed(state, mods)
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => {
                let action = self.update_escape_pressed(state);
                self.refresh_drag_ghost(state);
                action
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                state.middle_zoom = None;
                let action = self.update_right_pressed(state, bounds, cursor);
                self.refresh_drag_ghost(state);
                if self.prefs.swallow_right_release && cursor.position_in(bounds).is_some() {
                    Self::ending_release_hold(action)
                } else {
                    action
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                self.update_middle_pressed(state, bounds, cursor)
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)) => {
                self.update_right_released(state, bounds, cursor)
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                self.update_middle_released(state, bounds, cursor)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let action = if state.middle_zoom.is_some() {
                    self.update_middle_zoom_moved(state, bounds, cursor)
                } else {
                    self.update_cursor_moved(state, bounds, cursor)
                };
                self.refresh_drag_ghost(state);
                action
            }
            _ => None,
        }
    }
}
