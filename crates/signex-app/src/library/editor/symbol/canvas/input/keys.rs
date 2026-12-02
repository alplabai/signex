//! Keyboard handling — the `KeyPressed` branch of `Program::update`,
//! extracted verbatim. Escape cancels an in-progress multi-click draw;
//! Home and undo/redo keep their publish sites; letters match through
//! `keymap::shortcut_char`. Space, Ctrl+A and Delete follow the keymap.

use super::super::*;
use iced::widget::canvas;

impl SymbolCanvas<'_> {
    /// Handle a key press over the canvas.
    pub(in crate::library::editor::symbol::canvas) fn on_key_pressed(
        &self,
        state: &mut CanvasState,
        key: &iced::keyboard::Key,
        physical: iced::keyboard::key::Physical,
        modifiers: &iced::keyboard::Modifiers,
    ) -> Option<canvas::Action<CanvasAction>> {
        // Letters match on any layout (#2095): Cyrillic `я` is `z`.
        let letter = crate::keymap::shortcut_char(key, physical);
        match key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                // Esc drops the in-flight Polygon stash — no commit,
                // regardless of vertex count. The stash lives on the
                // editor model, so this needs its own publish (unlike
                // the other multi-click tools below, whose in-progress
                // state is purely local to `CanvasState`).
                if matches!(
                    self.tool,
                    SymbolTool::PlacePolygon | SymbolTool::PlaceBezier
                ) && !self.polygon_vertices.is_empty()
                {
                    state.polygon_cursor = None;
                    state.polygon_last_click_time = None;
                    state.polygon_last_click_pos = None;
                    return Some(
                        canvas::Action::publish(CanvasAction::PolygonCancel).and_capture(),
                    );
                }
                let cancelled = match self.tool {
                    SymbolTool::PlaceRectangle | SymbolTool::PlaceRoundRectangle
                        if state.rect_from.is_some() =>
                    {
                        state.rect_from = None;
                        state.rect_cursor = None;
                        true
                    }
                    SymbolTool::PlaceEllipticalArc if state.ellipse.is_active() => {
                        state.ellipse = Default::default();
                        true
                    }
                    SymbolTool::PlaceLine if state.line_from.is_some() => {
                        state.line_from = None;
                        state.line_cursor = None;
                        true
                    }
                    SymbolTool::PlaceCircle if state.circle_center.is_some() => {
                        state.circle_center = None;
                        state.circle_cursor = None;
                        true
                    }
                    SymbolTool::PlaceArc | SymbolTool::PlacePie
                        if state.arc_center.is_some() || state.arc_radius_start.is_some() =>
                    {
                        state.arc_center = None;
                        state.arc_radius_start = None;
                        state.arc_cursor = None;
                        state.arc_end_deg_unwrapped = None;
                        true
                    }
                    _ => false,
                };
                // An armed AddPin press is a gesture in flight too: drop
                // it so a later release cannot place a pin.
                let pin_cancelled = std::mem::take(&mut state.pin_armed);
                state.pin_cursor = None;
                if cancelled || pin_cancelled {
                    return Some(canvas::Action::capture());
                }
                // Nothing in flight: leave the key unclaimed so the app's
                // Esc ladder (modals, context menu, then "leave the tool")
                // decides — see `escape_editor_or_tool_reset`.
                None
            }
            // Enter commits the in-flight Polygon stash. The
            // dispatcher decides commit vs. discard from the vertex
            // count (see `SymbolEditorMsg::PolygonCommit`); the guard
            // here just avoids publishing a no-op when nothing has
            // been placed yet.
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                if self.tool == SymbolTool::PlacePolygon && self.polygon_vertices.len() >= 3 =>
            {
                state.polygon_cursor = None;
                state.polygon_last_click_time = None;
                state.polygon_last_click_pos = None;
                Some(canvas::Action::publish(CanvasAction::PolygonCommit).and_capture())
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Home) => {
                Some(canvas::Action::publish(CanvasAction::Fit))
            }
            // Space, Ctrl+A and Delete are not handled here: the app runs
            // them from the active keymap (`symbol_editor_keys.rs`).
            // Undo: Ctrl+Z
            iced::keyboard::Key::Character(_)
                if letter == Some('z') && modifiers.command() && !modifiers.shift() =>
            {
                Some(canvas::Action::publish(CanvasAction::Undo).and_capture())
            }
            // Redo: Ctrl+Y  or  Ctrl+Shift+Z
            iced::keyboard::Key::Character(_)
                if (letter == Some('y') && modifiers.command())
                    || (letter == Some('z') && modifiers.command() && modifiers.shift()) =>
            {
                Some(canvas::Action::publish(CanvasAction::Redo).and_capture())
            }
            _ => None,
        }
    }
}
