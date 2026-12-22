use super::super::*;

/// Max gap between two presses of a double-click.
const DOUBLE_CLICK_MS: u128 = 300;
/// Max cursor travel between the presses, in screen pixels. Screen space,
/// not world space: a fixed world distance grows with zoom-in and shrinks
/// with zoom-out, so the same hand wobble would count at one zoom and not
/// at another (#102).
const DOUBLE_CLICK_MAX_PX: f32 = 5.0;

/// `dist_px` is the screen-space distance between the two presses.
fn is_double_click(dt_ms: u128, dist_px: f32) -> bool {
    dt_ms < DOUBLE_CLICK_MS && dist_px < DOUBLE_CLICK_MAX_PX
}

impl SchematicCanvas<'_> {
    /// Whether the active tool turns a press into its own action (places,
    /// starts a shape, measures, breaks a wire) rather than selecting. Only
    /// Select, and Component with no part on the cursor, select instead.
    fn tool_places_on_click(&self) -> bool {
        use crate::app::Tool;
        // Listed in full so a new tool has to pick a side here.
        match self.prefs.current_tool {
            Tool::Select => false,
            Tool::Component => self.ghost_symbol.is_some() || self.prefs.power_port_pending,
            Tool::Wire
            | Tool::Bus
            | Tool::Label
            | Tool::Text
            | Tool::NoConnect
            | Tool::Junction
            | Tool::NoErcDirective
            | Tool::BusEntry
            | Tool::Line
            | Tool::Rectangle
            | Tool::Circle
            | Tool::Arc
            | Tool::Polyline
            | Tool::Sheet
            | Tool::DeviceSheet
            | Tool::SheetEntry
            | Tool::Measure
            | Tool::BreakWire
            | Tool::Blanket
            | Tool::CompileMask
            | Tool::DiffPair
            | Tool::Bezier
            | Tool::LinearDimension
            | Tool::AlignedDimension
            | Tool::Table
            | Tool::HarnessWire
            | Tool::HarnessConnector
            | Tool::HarnessEntry
            | Tool::NetParameters
            | Tool::Ellipse
            | Tool::EllipticalArc
            | Tool::RoundRectangle
            | Tool::SheetKeepout => true,
        }
    }

    /// Left-press: select, tool action, start box-select, or start drag-move.
    pub(in crate::canvas) fn update_left_pressed(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if let Some(cursor_pos) = cursor.position_in(bounds) {
            let world = self.camera().screen_to_world(cursor_pos, bounds);
            let wx = world.x as f64;
            let wy = world.y as f64;

            // Click-click Move / Move Selection: pick or drop (#271).
            if let Some(action) = self.update_move_pick_press(state, wx, wy) {
                return Some(action);
            }

            // A part on the cursor owns every press: it is placed, never a
            // double-click, a Ctrl-click, a hit-test, a drag-move or a box
            // select that would edit what is already on the sheet (#1252).
            let placing = self.prefs.placement.is_some();
            if placing {
                state.click_on_selected = false;
                state.move_origin = None;
                state.move_dragging = false;
                state.select_drag_start = None;
                state.select_drag_end = None;
                return Some(canvas::Action::publish(Message::CanvasEvent(
                    CanvasEvent::Clicked {
                        world_x: wx,
                        world_y: wy,
                    },
                )));
            }

            // Double-click detection (300ms, 5px threshold)
            let now = std::time::Instant::now();
            if let (Some(last_time), Some(last_pos)) =
                (state.last_click_time, state.last_click_screen)
            {
                let dt = now.duration_since(last_time);
                let dist = (cursor_pos.x - last_pos.0).hypot(cursor_pos.y - last_pos.1);
                if is_double_click(dt.as_millis(), dist) {
                    state.last_click_time = None;
                    state.last_click_screen = None;
                    state.select_drag_start = None;
                    state.click_on_selected = false;
                    return Some(canvas::Action::publish(Message::CanvasEvent(
                        CanvasEvent::DoubleClicked {
                            world_x: wx,
                            world_y: wy,
                            screen_x: cursor_pos.x,
                            screen_y: cursor_pos.y,
                        },
                    )));
                }
            }
            state.last_click_time = Some(now);
            state.last_click_screen = Some((cursor_pos.x, cursor_pos.y));

            // A press on a selected Bezier's handle holds that point; Shift
            // is free here because it mirrors the handles (see `bezier_grip`).
            state.bezier_drag = None;
            if !self.drawing_mode
                && !self.tool_places_on_click()
                && !state.ctrl_held
                && let Some(drag) = self.bezier_handle_at(cursor_pos, bounds, (wx, wy))
            {
                state.bezier_drag = Some(drag);
                state.grip_press = Some(cursor_pos);
                state.wire_grip = None;
                state.click_on_selected = false;
                state.move_origin = None;
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }
            // A press on a selected image's handle resizes it (`image_grip`).
            state.image_drag = None;
            if !self.drawing_mode
                && !self.tool_places_on_click()
                && !state.ctrl_held
                && let Some(drag) = self.image_handle_at(cursor_pos, bounds, (wx, wy))
            {
                state.image_drag = Some(drag);
                state.grip_press = Some(cursor_pos);
                state.wire_grip = None;
                state.click_on_selected = false;
                state.move_origin = None;
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }
            // A press on a selected timing diagram's grip scales it
            // (`timing_grip`, #3522).
            state.timing_drag = None;
            if !self.drawing_mode
                && !self.tool_places_on_click()
                && !state.ctrl_held
                && let Some(drag) = self.timing_grip_at(cursor_pos, bounds)
            {
                state.timing_drag = Some(drag);
                state.grip_press = Some(cursor_pos);
                state.wire_grip = None;
                state.click_on_selected = false;
                state.move_origin = None;
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }
            // A press on a resize grip of a selected object (`grips`, #4142).
            state.grip_drag = None;
            if !self.drawing_mode
                && !self.tool_places_on_click()
                && !state.ctrl_held
                && let Some(drag) = self.grip_drag_at(cursor_pos, bounds)
            {
                state.grip_drag = Some(drag);
                state.grip_press = Some(cursor_pos);
                state.wire_grip = None;
                state.click_on_selected = false;
                state.move_origin = None;
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }

            // A press on a selected wire's end grip arms a drag of that end
            // alone (see `wire_grip`).
            state.wire_grip = None;
            if !self.drawing_mode
                && !self.tool_places_on_click()
                && !state.ctrl_held
                && !state.shift_held
                && let Some(grip) = self.grip_at(cursor_pos, bounds)
            {
                state.wire_grip = Some(grip);
                state.click_on_selected = true;
                state.move_origin = Some((wx, wy));
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }

            // A click-to-place tool owns the press: it must not select or
            // arm a drag, whose release would publish the click again (#1764).
            // Classify the click target:
            //   - hit an already-selected item  → defer click, prepare drag
            //   - hit an unselected item       → publish click (selects it), prepare drag
            //   - hit empty space              → publish click, start box-select
            // Altium-style: clicking and dragging on an unselected item
            // should immediately select-and-drag in one gesture.
            let (on_selected, on_unselected_item) =
                if !self.drawing_mode && !self.tool_places_on_click() {
                    if let Some(hit) = self.slot.hit_item_at(
                        wx,
                        wy,
                        self.wire_widths(),
                        self.prefs.wire_class_revision,
                    ) {
                        let sel = self.selected.iter().any(|s| s.uuid == hit.uuid);
                        (sel, !sel)
                    } else {
                        (false, false)
                    }
                } else {
                    (false, false)
                };

            if on_selected && !state.ctrl_held {
                // Defer click — prepare for potential drag-to-move
                state.click_on_selected = true;
                state.move_origin = Some((wx, wy));
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                return Some(canvas::Action::capture());
            }

            if on_unselected_item && !state.ctrl_held {
                // Publish the click (which selects the item via HitAt)
                // AND prepare drag state. If the user crosses the drag
                // threshold before mouse-up, the motion handler promotes
                // this into a move gesture without a second click.
                // `and_capture()` keeps subsequent mouse events flowing
                // through this program so the drag detection stays live.
                state.click_on_selected = true;
                state.move_origin = Some((wx, wy));
                state.move_dragging = false;
                state.move_current = None;
                state.select_drag_start = None;
                let evt = if state.alt_held && !state.shift_held {
                    CanvasEvent::AltClicked {
                        world_x: wx,
                        world_y: wy,
                    }
                } else {
                    CanvasEvent::Clicked {
                        world_x: wx,
                        world_y: wy,
                    }
                };
                return Some(canvas::Action::publish(Message::CanvasEvent(evt)).and_capture());
            }

            // Normal click — publish immediately, start potential box-select
            state.click_on_selected = false;
            state.move_origin = None;
            state.move_dragging = false;
            // Don't track box-select during drawing mode (avoids spurious BoxSelect events)
            if !self.drawing_mode {
                state.select_drag_start = Some((wx, wy));
                state.select_drag_end = None;
            } else {
                state.select_drag_start = None;
                state.select_drag_end = None;
            }
            // Ctrl+Click toggles selection (add if missing, remove if
            // present). Shift+Click adds to selection (Altium-style).
            let evt = if state.ctrl_held || state.shift_held {
                CanvasEvent::CtrlClicked {
                    world_x: wx,
                    world_y: wy,
                }
            } else if state.alt_held {
                // A badge lists its blocks; anywhere else a plain click.
                CanvasEvent::AltClicked {
                    world_x: wx,
                    world_y: wy,
                }
            } else {
                CanvasEvent::Clicked {
                    world_x: wx,
                    world_y: wy,
                }
            };
            return Some(canvas::Action::publish(Message::CanvasEvent(evt)));
        }
        None
    }

    /// Left-release: finish drag-move, deferred click, or box-select.
    pub(in crate::canvas) fn update_left_released(
        &self,
        state: &mut CanvasState,
    ) -> Option<canvas::Action<Message>> {
        if let Some(drag) = state.bezier_drag.take() {
            return Some(drag.dropped());
        }
        if let Some(drag) = state.image_drag.take() {
            return Some(drag.dropped());
        }
        if let Some(drag) = state.timing_drag.take() {
            return Some(drag.dropped());
        }
        if let Some(drag) = state.grip_drag.take() {
            return Some(drag.dropped());
        }
        self.drop_stale_float(state);
        // A click-click move keeps floating through the picking press's
        // release; only the next press drops it.
        if state.is_floating() {
            return Some(canvas::Action::capture());
        }

        // Case 1: Drag-to-move in progress → commit the move
        if state.move_dragging {
            // A grip drag drops the one end it holds where its ghost showed it.
            if let Some(grip) = state.held_grip() {
                let end = (self.active_snapshot())
                    .and_then(|sheet| super::super::wire_grip::grip_end(sheet, grip));
                let target = self.drag_delta(state).zip(end);
                let connections = state.move_connections();
                state.clear_move();
                if let Some(((dx, dy), end)) = target
                    && (dx.abs() > 0.01 || dy.abs() > 0.01)
                {
                    return Some(canvas::Action::publish(Message::CanvasEvent(
                        CanvasEvent::WireEndDragged {
                            wire: grip.wire,
                            start: grip.start,
                            x: end.x + dx,
                            y: end.y + dy,
                            connections,
                        },
                    )));
                }
                return Some(dropped_in_place());
            }
            if let (Some(origin), Some(current)) = (state.move_origin, state.move_current) {
                let dx = current.0 - origin.0;
                let dy = current.1 - origin.1;
                let connections = state.move_connections();
                state.move_dragging = false;
                state.move_origin = None;
                state.move_current = None;
                state.click_on_selected = false;
                if dx.abs() > 0.01 || dy.abs() > 0.01 {
                    return Some(canvas::Action::publish(Message::CanvasEvent(
                        CanvasEvent::MoveSelected {
                            dx,
                            dy,
                            connections,
                        },
                    )));
                }
            }
            return Some(dropped_in_place());
        }

        // Case 2: Click was on selected item but didn't drag → deferred click
        if state.click_on_selected {
            state.click_on_selected = false;
            state.wire_grip = None;
            if let Some(origin) = state.move_origin.take() {
                return Some(canvas::Action::publish(Message::CanvasEvent(
                    CanvasEvent::Clicked {
                        world_x: origin.0,
                        world_y: origin.1,
                    },
                )));
            }
            return None;
        }

        // Case 3: Box-select drag
        if let (Some(start), Some(end)) =
            (state.select_drag_start.take(), state.select_drag_end.take())
        {
            let dx = (end.0 - start.0).abs();
            let dy = (end.1 - start.1).abs();
            if dx > 2.0 || dy > 2.0 {
                return Some(canvas::Action::publish(Message::CanvasEvent(
                    CanvasEvent::BoxSelect {
                        x1: start.0.min(end.0),
                        y1: start.1.min(end.1),
                        x2: start.0.max(end.0),
                        y2: start.1.max(end.1),
                        direction: BoxDirection::of_drag(start.0, end.0),
                    },
                )));
            }
            // Too small to select with: the box drawn so far goes.
            return Some(canvas::Action::request_redraw());
        } else {
            state.select_drag_start = None;
        }
        None
    }

    /// Right-press: cancel drag, else start pan or Active Bar dropdown.
    pub(in crate::canvas) fn update_right_pressed(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        // Abort a floating move or in-progress drag — matches Altium / Esc.
        // `pan_moved` makes the matching right-release read as a drag, so the
        // press that cancelled does not also open the context menu.
        if state.bezier_drag.take().is_some()
            || state.image_drag.take().is_some()
            || state.timing_drag.take().is_some()
            || state.grip_drag.take().is_some()
        {
            state.pan_moved = true;
            return Some(canvas::Action::capture());
        }
        if state.is_floating() {
            state.clear_move();
            state.pan_moved = true;
            return Some(canvas::Action::capture());
        }
        if state.move_dragging || state.click_on_selected {
            state.wire_grip = None;
            state.move_dragging = false;
            state.click_on_selected = false;
            state.move_origin = None;
            state.move_current = None;
            state.pan_moved = true;
            return Some(canvas::Action::capture());
        }
        if let Some(pos) = cursor.position_in(bounds) {
            // Active Bar zone: top margin + bar height + slack, centered.
            let metrics = self.prefs.active_bar_size.metrics();
            if pos.y < crate::active_bar::bar_zone_height_for(&metrics) {
                // Calculate which Active Bar button was right-clicked
                let tool = self.prefs.current_tool;
                if let Some(rel_x) = self.active_bar_x(pos, bounds)
                    && let Some(menu) = crate::active_bar::menu_at(tool, rel_x, &metrics)
                {
                    // Read as a drag, so this press's release leaves the tool.
                    state.pan_moved = true;
                    return Some(canvas::Action::publish(Message::ActiveBar(
                        crate::active_bar::ActiveBarMsg::ToggleMenu(menu),
                    )));
                }
                // Prevent panning when right-clicking in the Active Bar zone
                return Some(canvas::Action::capture());
            }
            state.panning = true;
            state.pan_moved = false;
            state.last_pan_pos = Some(pos);
        }
        Some(canvas::Action::capture())
    }

    /// `pos` (canvas space) measured from the Active Bar's left edge, when
    /// `pos` is on the bar's row and within its width.
    fn active_bar_x(&self, pos: iced::Point, bounds: Rectangle) -> Option<f32> {
        let metrics = self.prefs.active_bar_size.metrics();
        if pos.y >= crate::active_bar::bar_zone_height_for(&metrics) {
            return None;
        }
        let tool = self.prefs.current_tool;
        let bar_width = crate::active_bar::bar_width_for(tool, &metrics);
        // The bar sits where the overlay draws it, in window space;
        // `bounds.x` is this canvas's window-space left edge.
        let bar_x =
            crate::active_bar::bar_left_in(tool, self.prefs.active_bar_span, &metrics) - bounds.x;
        let rel_x = pos.x - bar_x;
        (rel_x >= 0.0 && rel_x < bar_width).then_some(rel_x)
    }

    /// `action` for a right press on the canvas while a release is held back:
    /// that release was lost, so this press ends the hold.
    pub(in crate::canvas) fn ending_release_hold(
        action: Option<canvas::Action<Message>>,
    ) -> Option<canvas::Action<Message>> {
        let message = action.and_then(|action| action.into_inner().0);
        Some(
            canvas::Action::publish(message.unwrap_or(Message::ActiveBar(
                crate::active_bar::ActiveBarMsg::RightReleaseSwallowed,
            )))
            .and_capture(),
        )
    }

    /// Right-release: stop pan, context menu, or cancel drawing.
    pub(in crate::canvas) fn update_right_released(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let did_pan = state.pan_moved;
        state.panning = false;
        state.pan_moved = false;
        state.last_pan_pos = None;
        // The bar took the press; in one event batch its hold is not set
        // yet when the release gets here, so the bar's area holds it too.
        let on_bar = cursor
            .land()
            .position_in(bounds)
            .is_some_and(|pos| self.active_bar_x(pos, bounds).is_some());
        if self.prefs.swallow_right_release || (!did_pan && on_bar) {
            return Some(
                canvas::Action::publish(Message::ActiveBar(
                    crate::active_bar::ActiveBarMsg::RightReleaseSwallowed,
                ))
                .and_capture(),
            );
        }
        if !did_pan {
            // A release over a layer drawn above the canvas (a flyout) is
            // not the canvas's: it ends no drawing, as it opens no menu.
            if self.drawing_mode && cursor.position_in(bounds).is_some() {
                // Right-click cancels wire drawing (Altium behavior)
                return Some(canvas::Action::publish(Message::Tool(
                    ToolMessage::CancelDrawing,
                )));
            }
            // Show context menu at screen position
            if let Some(cursor_pos) = cursor.position_in(bounds) {
                let screen_x = bounds.x + cursor_pos.x;
                let screen_y = bounds.y + cursor_pos.y;
                return Some(canvas::Action::publish(Message::ContextMenu(
                    ContextMenuMsg::Show(screen_x, screen_y),
                )));
            }
        }
        Some(canvas::Action::capture())
    }

    /// Cursor motion: pan, track drag-move / box-select, hover reporting.
    pub(in crate::canvas) fn update_cursor_moved(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if let Some(action) = self.update_bezier_drag(state, bounds, cursor) {
            return Some(action);
        }
        if let Some(action) = self.update_image_drag(state, bounds, cursor) {
            return Some(action);
        }
        if let Some(action) = self.update_timing_drag(state, bounds, cursor) {
            return Some(action);
        }
        if let Some(action) = self.update_grip_drag(state, bounds, cursor) {
            return Some(action);
        }
        self.drop_stale_float(state);
        let inside = cursor.position_in(bounds).is_some();
        let was_inside = std::mem::replace(&mut state.pointer_inside, inside);
        if was_inside && !inside {
            return Some(canvas::Action::publish(Message::CanvasEvent(
                CanvasEvent::CursorLeft,
            )));
        }
        if let Some(cursor_pos) = cursor.position_in(bounds) {
            // Pan if the right button is held
            if state.panning {
                let mut pan_just_started = false;
                if let Some(last) = state.last_pan_pos {
                    let dx = cursor_pos.x - last.x;
                    let dy = cursor_pos.y - last.y;
                    if (dx.abs() > 2.0 || dy.abs() > 2.0) && !state.pan_moved {
                        state.pan_moved = true;
                        pan_just_started = true;
                    }
                    self.camera_mut().pan(dx, dy);
                }
                state.last_pan_pos = Some(cursor_pos);
                // On the very first frame where the pan actually
                // moves, close the context menu (matches Altium:
                // right-drag-to-pan dismisses the menu). Skipping
                // the ViewMoved publish for this one frame is
                // harmless — `camera.pan` above already moved the
                // view and the next cursor tick will publish
                // normally.
                if pan_just_started {
                    return Some(
                        canvas::Action::publish(Message::ContextMenu(ContextMenuMsg::Close))
                            .and_capture(),
                    );
                }
                return Some(
                    canvas::Action::publish(Message::CanvasEvent(CanvasEvent::ViewMoved))
                        .and_capture(),
                );
            }

            // Track drag-to-move (selected items)
            if state.click_on_selected || state.is_floating() {
                let world = self.camera().screen_to_world(cursor_pos, bounds);
                let wx = world.x as f64;
                let wy = world.y as f64;
                if let Some(origin) = state.move_origin {
                    let dist = ((wx - origin.0).powi(2) + (wy - origin.1).powi(2)).sqrt();
                    if dist > 1.0 {
                        // Exceeded threshold — switch to move mode
                        state.move_dragging = true;
                    }
                }
                if state.move_dragging {
                    // Snap the *delta*, not the absolute cursor. This keeps
                    // the dragged item on-grid during the live preview
                    // (origin may be off-grid, but offset stays a grid
                    // multiple so object_start + offset stays on grid).
                    let (mx, my) = if let (Some(origin), true) = (
                        state.move_origin,
                        self.prefs.snap_enabled && self.prefs.snap_grid_mm > 0.0,
                    ) {
                        let g = self.prefs.snap_grid_mm;
                        let dx = ((wx - origin.0) / g).round() * g;
                        let dy = ((wy - origin.1) / g).round() * g;
                        (origin.0 + dx, origin.1 + dy)
                    } else {
                        (wx, wy)
                    };
                    state.move_current = Some((mx, my));
                }
            }

            // Track drag-to-select
            if state.select_drag_start.is_some() && !state.click_on_selected {
                let world = self.camera().screen_to_world(cursor_pos, bounds);
                state.select_drag_end = Some((world.x as f64, world.y as f64));
            }

            // Regular hover — update cursor position for status bar
            let world = self.camera().screen_to_world(cursor_pos, bounds);
            let zoom_pct = self.camera().zoom_percent();
            // A held button and an armed lasso report every move, from the
            // move right after its anchoring click on; a hover once a frame
            // (#3946).
            let lasso = self.lasso_polygon.is_some();
            let held = state.hover.is_pressed() || lasso;
            return Some(
                match state.hover.moved((world.x, world.y, zoom_pct), held) {
                    Some((x, y, zoom_pct)) => {
                        canvas::Action::publish(Message::CanvasEvent(CanvasEvent::CursorAt {
                            x,
                            y,
                            zoom_pct,
                        }))
                    }
                    None => canvas::Action::request_redraw(),
                },
            );
        }
        None
    }
}

/// A move or grip drag let go of where it began. Nothing moved, but the
/// overlay drops its ghost and the status bar, which reads the move's
/// notice, is drawn again: `CursorMoved` does both (#3968).
fn dropped_in_place() -> canvas::Action<Message> {
    canvas::Action::publish(Message::CanvasEvent(CanvasEvent::CursorMoved))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::canvas::tests::test_prefs_styled;
    use signex_types::net_class::NetClassStyle;
    use signex_types::schematic::{Point as SheetPoint, SchematicSheet, Wire};

    const WIRE: uuid::Uuid = uuid::Uuid::from_u128(11);

    fn slot_with_wire() -> CanvasSlot {
        let sheet = SchematicSheet {
            wires: vec![Wire {
                uuid: WIRE,
                start: SheetPoint::new(10.0, 10.0),
                end: SheetPoint::new(30.0, 10.0),
                // Unset, so a class width applies: an explicit one beats it (#2026).
                stroke_width: 0.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut slot = CanvasSlot::new();
        slot.set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
        slot
    }

    /// Press the left button at world `(20, 11.5)`, 1.5 mm off the wire, with
    /// `styles` as the canvas's net-class styles. Returns whether the press
    /// landed on an item and so armed a drag.
    /// What a left release makes the canvas do: its message and whether it
    /// asks for a frame.
    fn released(view: &SchematicCanvas<'_>, state: &mut CanvasState) -> (Option<Message>, bool) {
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let at = mouse::Cursor::Available(iced::Point::new(400.0, 300.0));
        let Some(action) = view.dispatch_event(state, &release, bounds, at) else {
            return (None, false);
        };
        let (message, redraw, _) = action.into_inner();
        (message, redraw != iced::window::RedrawRequest::Wait)
    }

    /// #3968: a marquee too small to select with still goes from the screen
    /// on its release; nothing else draws a frame for it.
    #[test]
    fn a_marquee_too_small_to_select_is_cleared_with_a_frame() {
        let slot = slot_with_wire();
        let (overrides, filters, styles) = Default::default();
        let view = SchematicCanvas::new(&slot, test_prefs_styled(&overrides, &filters, &styles));
        let mut state = CanvasState {
            select_drag_start: Some((10.0, 10.0)),
            select_drag_end: Some((11.5, 10.5)),
            ..Default::default()
        };
        let (message, asks) = released(&view, &mut state);
        assert!(message.is_none(), "{message:?}");
        assert!(asks, "no frame for the marquee drawn so far");
        assert!(state.select_drag_start.is_none() && state.select_drag_end.is_none());
    }

    /// #3968: a wire end's grip let go of where it began moves nothing; the
    /// release still sends a message, which drops the ghost and the notice.
    #[test]
    fn a_grip_let_go_of_where_it_began_still_sends_a_message() {
        let slot = slot_with_wire();
        let (overrides, filters, styles) = Default::default();
        let view = SchematicCanvas::new(&slot, test_prefs_styled(&overrides, &filters, &styles));
        let mut state = CanvasState {
            wire_grip: Some(crate::canvas::wire_grip::WireGrip {
                wire: WIRE,
                start: true,
            }),
            move_dragging: true,
            move_origin: Some((10.0, 10.0)),
            move_current: Some((10.0, 10.0)),
            ..Default::default()
        };
        let (message, _) = released(&view, &mut state);
        assert!(
            matches!(
                message,
                Some(Message::CanvasEvent(CanvasEvent::CursorMoved))
            ),
            "{message:?}"
        );
        assert!(state.held_grip().is_none(), "the grip is let go of");
    }

    /// #3968: a move let go of where it began moves nothing, yet the status
    /// bar's drag notice goes: the release sends a message, and after it the
    /// app shows no notice.
    #[test]
    fn a_move_let_go_of_where_it_began_clears_the_status_notice() {
        let (mut app, _task) = crate::app::Signex::new();
        let window = iced::window::Id::unique();
        let message = {
            let slot = app.interaction_state.canvas_for_window(window);
            slot.move_behaviour.set(Some(true));
            assert!(
                app.status_activity(window).is_some(),
                "the drag notice shows"
            );
            let (overrides, filters, styles) = Default::default();
            let view = SchematicCanvas::new(slot, test_prefs_styled(&overrides, &filters, &styles));
            let mut state = CanvasState {
                move_dragging: true,
                move_origin: Some((5.0, 5.0)),
                move_current: Some((5.0, 5.0)),
                ..Default::default()
            };
            let (message, _) = released(&view, &mut state);
            assert!(!state.move_dragging);
            message.expect("a message, so the view runs again")
        };
        assert!(matches!(
            message,
            Message::CanvasEvent(CanvasEvent::CursorMoved)
        ));
        let _ = app.update(message);
        assert!(
            app.status_activity(window).is_none(),
            "the drag notice stays"
        );
    }

    fn press_lands_on_an_item(styles: &crate::schematic_runtime::WireClassStyles) -> bool {
        let slot = slot_with_wire();
        let (ox, oy, scale) = slot.live_camera();
        let at = iced::Point::new(20.0 * scale + ox, 11.5 * scale + oy);
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let (overrides, filters) = Default::default();
        let view = SchematicCanvas::new(&slot, test_prefs_styled(&overrides, &filters, styles));
        let mut state = CanvasState::default();

        let _ = view.update_left_pressed(&mut state, bounds, mouse::Cursor::Available(at));

        state.click_on_selected
    }

    #[test]
    fn a_press_is_hit_at_the_width_the_wire_is_drawn_at() {
        let no_styles = crate::schematic_runtime::WireClassStyles::new();
        assert!(
            !press_lands_on_an_item(&no_styles),
            "1.5 mm off a default-width wire is empty space"
        );

        let mut wide = crate::schematic_runtime::WireClassStyles::new();
        wide.insert(
            WIRE,
            NetClassStyle {
                color: None,
                wire_width_mm: Some(2.0),
                line: None,
            },
        );
        assert!(
            press_lands_on_an_item(&wide),
            "the class width widens what a press can grab"
        );
    }

    /// A press reads the hover hit index, so the first press builds it and
    /// later ones reuse it instead of testing the whole sheet again.
    #[test]
    fn a_press_goes_through_the_cached_hit_index() {
        let mut slot = slot_with_wire();
        let sheet = slot.active_snapshot().expect("snapshot").clone();
        slot.set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet_at(&sheet, 1),
        ));
        assert!(slot.hit_cache.borrow().is_none());
        let (ox, oy, scale) = slot.live_camera();
        let at = iced::Point::new(20.0 * scale + ox, 10.0 * scale + oy);
        let bounds = Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let styles = crate::schematic_runtime::WireClassStyles::new();
        let (overrides, filters) = Default::default();
        let view = SchematicCanvas::new(&slot, test_prefs_styled(&overrides, &filters, &styles));
        let mut state = CanvasState::default();

        let _ = view.update_left_pressed(&mut state, bounds, mouse::Cursor::Available(at));

        assert!(slot.hit_cache.borrow().is_some());
    }

    #[test]
    fn threshold_is_in_screen_pixels() {
        assert!(is_double_click(100, 4.0));
        assert!(!is_double_click(100, 8.0));
        // Too slow is never a double-click.
        assert!(!is_double_click(300, 0.0));
    }
}
