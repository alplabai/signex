//! Pointer mechanics — button-press / button-release / cursor-move
//! dispatchers plus the classification helpers they share (snap
//! resolution, empty-press arming, drag-tick move publishing, and the
//! cursor-move cache/hover tail).
//!
//! The press/release dispatchers walk their per-tool arms (in
//! `tools.rs` / `release.rs`) in the original top-to-bottom order; the
//! secondary-button (pan / context-menu) handling lives here.

use iced::mouse;
use iced::widget::canvas;
use iced::{Point, Rectangle};

use crate::library::editor::footprint::sketch_mode::SketchCanvasMsg;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use crate::library::editor::footprint::snap;
use crate::library::editor::footprint::snap_objects::ObjectTargets;
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};

use super::super::hit_test::{sketch_glyph_at, sketch_snap, sketch_snap_except};
use super::super::{
    DRAG_THRESHOLD_PX, DragState, FootprintCanvas, FootprintCanvasState, silk_f_hit_at,
};

impl FootprintCanvas<'_> {
    // ---- Button pressed ---------------------------------------------

    pub(in crate::library::editor::footprint::canvas) fn on_button_pressed(
        &self,
        cstate: &mut FootprintCanvasState,
        button: &mouse::Button,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if *button == mouse::Button::Middle {
            return self.on_middle_pressed(cstate, bounds, cursor);
        }
        if *button == mouse::Button::Right {
            cstate.middle_zoom = None;
            return self.on_secondary_pressed(cstate, button, bounds, cursor);
        }
        if *button == mouse::Button::Left
            && let Some(cursor_pos) = cursor.position_in(bounds)
        {
            return self.on_primary_pressed(cstate, cursor_pos);
        }
        None
    }

    /// Right press — right-click tool cancel (schematic parity),
    /// otherwise start a pan.
    fn on_secondary_pressed(
        &self,
        cstate: &mut FootprintCanvasState,
        button: &mouse::Button,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        // v0.15 — schematic-parity tool cancel. Right-click while a
        // non-Select tool is active cancels the tool back to Select
        // instead of starting a pan.
        use crate::library::editor::footprint::state::{
            EditorMode, PadsTool, SketchTool, ToolPending,
        };
        if *button == mouse::Button::Right {
            // v0.27 — Lasso Select right-click commits the polygon.
            if self.state.lasso_mode_active {
                return Some(
                    canvas::Action::publish(LibraryMessage::EditorEvent {
                        library_path: self.address.library_path.clone(),
                        table: self.address.table.clone(),
                        row_id: self.address.row_id,
                        msg: EditorMsg::Footprint(FootprintEditorMsg::LassoCommit),
                    })
                    .and_capture(),
                );
            }
            // v0.27 — Touching Line right-click cancels.
            if self.state.touching_line_active {
                return Some(
                    canvas::Action::publish(LibraryMessage::EditorEvent {
                        library_path: self.address.library_path.clone(),
                        table: self.address.table.clone(),
                        row_id: self.address.row_id,
                        msg: EditorMsg::Footprint(FootprintEditorMsg::TouchingLineCancel),
                    })
                    .and_capture(),
                );
            }
            let cancel_msg: Option<EditorMsg> = match self.state.mode {
                EditorMode::Normal => {
                    if self.state.pads_tool != PadsTool::Select {
                        Some(EditorMsg::Footprint(FootprintEditorMsg::SetPadsTool(
                            PadsTool::Select,
                        )))
                    } else if self.state.renumber.is_some() {
                        // A right click finishes Renumber Pads (mockup row 220).
                        Some(EditorMsg::Footprint(FootprintEditorMsg::Renumber(
                            crate::library::editor::footprint::RenumberMsg::Finished,
                        )))
                    } else {
                        None
                    }
                }
                EditorMode::Sketch => {
                    let tool_active = self.state.active_tool != SketchTool::Select;
                    let pending_active = !matches!(self.state.tool_pending, ToolPending::Idle);
                    if tool_active || pending_active {
                        Some(EditorMsg::Footprint(FootprintEditorMsg::SketchSetTool(
                            SketchTool::Select,
                        )))
                    } else {
                        None
                    }
                }
                EditorMode::View3d => None,
            };
            if let Some(msg) = cancel_msg {
                return Some(
                    canvas::Action::publish(LibraryMessage::EditorEvent {
                        library_path: self.address.library_path.clone(),
                        table: self.address.table.clone(),
                        row_id: self.address.row_id,
                        msg,
                    })
                    .and_capture(),
                );
            }
        }
        // Right with no active tool → start a pan as usual.
        cstate.panning = true;
        cstate.last_pan_pos = cursor.position_in(bounds);
        // v0.26 — track motion so right-release without pan motion
        // opens the context menu instead.
        cstate.pan_moved = false;
        Some(canvas::Action::capture())
    }

    /// Left press — walk the per-tool click arms in order. First one
    /// to claim the click returns; the empty-canvas tail arms the
    /// pending drag + rubber-band.
    fn on_primary_pressed(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        // A guide armed from the Guides + takes the click first (#2727).
        if let Some(a) = self.try_guide_place(cstate, cursor_pos) {
            return Some(a);
        }
        // An armed centre pick takes the click before any tool does (#3232).
        if let Some(a) = self.try_centre_pick(cstate, cursor_pos) {
            return Some(a);
        }
        // Click to renumber owns the left press (mockup row 220).
        if let Some(a) = self.try_renumber_click(cstate, cursor_pos) {
            return Some(a);
        }
        if let Some(a) = self.try_lasso_add_vertex(cstate, cursor_pos) {
            return Some(a);
        }
        if let Some(a) = self.try_touching_line_click(cstate, cursor_pos) {
            return Some(a);
        }
        if let Some(a) = self.try_sketch_glyph_click(cstate, cursor_pos) {
            return Some(a);
        }
        let raw_world = cstate.screen_to_world(cursor_pos);
        let world = self.primary_press_snap(cstate, raw_world);
        if let Some(a) = self.try_round_handle_grab(cstate, cursor_pos, world) {
            return Some(a);
        }
        // #361 — the armed "Drag Track End" tool wins the click before
        // the generic Point / Line grabs so it can bias to the segment's
        // nearer endpoint (see `try_drag_track_end_grab`).
        if let Some(a) = self.try_drag_track_end_grab(cstate, cursor_pos, world) {
            return Some(a);
        }
        if let Some(a) = self.try_sketch_point_grab(cstate, cursor_pos, raw_world, world) {
            return Some(a);
        }
        if let Some(a) = self.try_sketch_line_grab(cstate, cursor_pos, world) {
            return Some(a);
        }
        if let Some(a) = self.try_closed_loop_select(world) {
            return Some(a);
        }
        if let Some(a) = self.try_pad_grab(cstate, cursor_pos, world) {
            return Some(a);
        }
        if let Some(a) = self.try_silk_select(cstate, world) {
            return Some(a);
        }
        if let Some(a) = self.try_layer_graphic_select(cstate, world) {
            return Some(a);
        }
        self.primary_press_empty(cstate, cursor_pos, world)
    }

    /// v0.18.8 / v0.27 — resolve the press-time world position: Select
    /// tools use the raw cursor (so a click can target a specific
    /// entity), placement tools go through `snap::snap_cursor`. Also
    /// updates `cstate.last_snap` for the snap-kind badge.
    fn primary_press_snap(
        &self,
        cstate: &mut FootprintCanvasState,
        raw_world: (f64, f64),
    ) -> (f64, f64) {
        use crate::library::editor::footprint::state::{EditorMode, PadsTool, SketchTool};
        // #361 — DragTrackEnd is a grab gesture, not a placement tool:
        // at press time it must hit-test the RAW cursor (so the line
        // under the cursor is found, not a snapped position) and leave
        // the snap badge clear, exactly like Select. Vertex snapping is
        // re-enabled once the endpoint drag is in flight — see
        // `pointer_move_world`, whose drag-active branch already keeps
        // snapping alive for a `sketch_point` drag.
        let select_mode = (matches!(self.state.mode, EditorMode::Sketch)
            && matches!(
                self.state.active_tool,
                SketchTool::Select | SketchTool::DragTrackEnd
            ))
            || (matches!(self.state.mode, EditorMode::Normal)
                && self.state.pads_tool == PadsTool::Select);
        if select_mode {
            cstate.last_snap = None;
            raw_world
        } else {
            let point_hit = sketch_snap(self.sketch, cstate, raw_world);
            let infer = self.snap_infers(cstate);
            let result = snap::snap_cursor_among(
                raw_world,
                self.sketch,
                self.state,
                self.content,
                point_hit,
                infer,
                Some(self.object_targets(None)),
            );
            cstate.last_snap = Some(result);
            result.pos
        }
    }

    /// The footprint objects this canvas snaps to; the dragged pad, and the
    /// selection it carries, are left out.
    pub(super) fn object_targets(&self, moving: Option<(usize, bool)>) -> ObjectTargets<'_> {
        ObjectTargets {
            silk_f: self.silk_f,
            silk_b: self.silk_b,
            body: self.body_3d,
            moving_pad: moving.map(|(idx, _)| idx),
            moving_selection: moving.is_some_and(|(_, with_selection)| with_selection),
        }
    }

    /// The Points a drag carries with it, which it must not snap to.
    fn dragged_points(&self, drag: Option<DragState>) -> [Option<SketchEntityId>; 2] {
        let Some(drag) = drag else {
            return [None, None];
        };
        if drag.sketch_point.is_some() {
            return [drag.sketch_point, None];
        }
        drag.sketch_line
            .and_then(|line| self.sketch?.entities.iter().find(|e| e.id == line))
            .and_then(|e| match e.kind {
                EntityKind::Line { start, end } => Some([Some(start), Some(end)]),
                _ => None,
            })
            .unwrap_or([None, None])
    }

    /// Whether the cursor snap may infer: not while Ctrl is held with a
    /// sketch drawing tool armed (mockup row 188, "Ctrl while drawing turns off the
    /// ±5° snap"); point reuse, guides and grid still apply.
    fn snap_infers(&self, cstate: &FootprintCanvasState) -> bool {
        use crate::library::editor::footprint::state::EditorMode;
        !(cstate.current_modifiers.command()
            && self.state.mode == EditorMode::Sketch
            && self.state.active_tool.is_drawing())
    }

    /// Empty-area press — stash a pending click-add drag (commit on
    /// release) and, for the Select tool, arm the rubber-band anchor.
    fn primary_press_empty(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::{EditorMode, PadsTool, SketchTool};
        // Empty area → pending click-add. We can't add yet because a
        // drag may follow; commit on release.
        cstate.drag = Some(DragState {
            pad_idx: usize::MAX,
            sketch_point: None,
            sketch_line: None,
            grab_offset_mm: (world.0, world.1),
            last_world: world,
            press_screen: cursor_pos,
            moved: false,
            with_selection: false,
            press_modifiers: cstate.current_modifiers,
        });
        // v0.26-I + v0.27 — Select-tool empty-canvas press arms the
        // rubber-band rectangle for Pads mode + Sketch mode.
        let arm_rubber = matches!(self.state.mode, EditorMode::Normal)
            && self.state.pads_tool == PadsTool::Select
            || matches!(self.state.mode, EditorMode::Sketch)
                && self.state.active_tool == SketchTool::Select;
        if arm_rubber {
            cstate.box_select_anchor_screen = Some(cursor_pos);
            cstate.box_select_current_screen = Some(cursor_pos);
        }
        Some(canvas::Action::capture())
    }

    /// `msg` for this canvas's editor, as the canvas publishes it.
    pub(in crate::library::editor::footprint::canvas) fn sketch_canvas_event(
        &self,
        msg: SketchCanvasMsg,
    ) -> LibraryMessage {
        LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::SketchCanvas(msg)),
        }
    }

    /// Select tool in sketch mode (mockup row 187, mockup row 191): a click on a value edits it
    /// in place, on a pattern glyph selects (or drops) the pattern, on an
    /// instance slot of the selected pattern suppresses it or brings it
    /// back. While a value is edited, a click anywhere else drops the edit.
    /// Anything else is left to the arms below.
    fn try_sketch_glyph_click(
        &self,
        cstate: &FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use super::super::glyph_layout::{GlyphFace, GlyphTarget};
        use crate::library::editor::footprint::state::sketch_overlay::ValueTarget;
        use crate::library::editor::footprint::state::{EditorMode, SketchTool};
        if self.state.mode != EditorMode::Sketch || self.state.active_tool != SketchTool::Select {
            return None;
        }
        let glyph = sketch_glyph_at(self.sketch, self.state, self.content, cstate, cursor_pos);
        let editing = self.state.sketch_overlay.value_edit.is_some();
        let msg = match glyph.as_ref().map(|g| (g.target, &g.face)) {
            Some((_, GlyphFace::Value { editing: true, .. })) => {
                return Some(canvas::Action::capture());
            }
            Some((GlyphTarget::Constraint(id), GlyphFace::Value { .. })) => {
                SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(id))
            }
            Some((GlyphTarget::PatternValue(array, field), _)) => {
                SketchCanvasMsg::ValueEditOpened(ValueTarget::Pattern(array, field))
            }
            Some((GlyphTarget::Pattern(array), GlyphFace::Pattern { selected, .. })) => {
                SketchCanvasMsg::PatternSelected((!*selected).then_some(array))
            }
            Some((GlyphTarget::Instance { array, i, j }, _)) => {
                SketchCanvasMsg::InstanceSuppressionToggled { array, i, j }
            }
            _ if editing => SketchCanvasMsg::ValueEditCancelled,
            _ => return None,
        };
        self.cache.clear();
        Some(canvas::Action::publish(self.sketch_canvas_event(msg)).and_capture())
    }

    // ---- Button released --------------------------------------------

    pub(in crate::library::editor::footprint::canvas) fn on_button_released(
        &self,
        cstate: &mut FootprintCanvasState,
        button: &mouse::Button,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if *button == mouse::Button::Right {
            return self.on_secondary_released(cstate, button, bounds, cursor);
        }
        if *button == mouse::Button::Left {
            return self.on_primary_released(cstate, bounds, cursor);
        }
        None
    }

    /// Right release — a release that did not pan opens the context
    /// menu (pad → silk → empty hit priority).
    fn on_secondary_released(
        &self,
        cstate: &mut FootprintCanvasState,
        button: &mouse::Button,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        // v0.26-J — only treat the release as a context-menu trigger
        // when the matching press actually started a pan.
        let was_panning = cstate.panning;
        let did_pan = cstate.pan_moved;
        cstate.panning = false;
        cstate.last_pan_pos = None;
        cstate.pan_moved = false;
        if was_panning
            && !did_pan
            && *button == mouse::Button::Right
            && let Some(cursor_pos) = cursor.position_in(bounds)
        {
            // A constraint glyph or value, or a pattern glyph, opens its own
            // menu instead (mockup row 188).
            if let Some(a) = self.released_secondary_on_glyph(cstate, cursor_pos) {
                return Some(a);
            }
            // Window-absolute screen coords for the overlay.
            let screen_x = bounds.x + cursor_pos.x;
            let screen_y = bounds.y + cursor_pos.y;
            // v0.26-B/C — hit-test pads first (top z-order), then silk,
            // then Empty.
            use crate::library::editor::footprint::state::FootprintContextTarget;
            let world = cstate.screen_to_world(cursor_pos);
            let tol = 4.0_f64 / (cstate.scale.max(1.0) as f64);
            // A pattern instance, by its slot: a pad of a pattern gets
            // Suppress instance in its menu, a suppressed slot (no pad
            // there) Restore instance (mockup row 221).
            use super::pattern_hit::Reach;
            let instance_at = |at: (f64, f64), reach: Reach| {
                let (sketch, solve) = (self.sketch?, self.content.last_solve.as_ref()?);
                super::pattern_hit::instance_at(sketch, solve, at, reach)
            };
            let target = if let Some(idx) = self.state.pad_at(self.content, world.0, world.1) {
                let on_pattern = self
                    .content
                    .pads
                    .get(idx)
                    .and_then(|pad| instance_at(pad.position_mm, Reach::Pad));
                match on_pattern {
                    Some(instance) => FootprintContextTarget::PatternPad { pad: idx, instance },
                    None => FootprintContextTarget::Pad(idx),
                }
            } else if let Some(instance) = instance_at(world, Reach::Click(tol)) {
                FootprintContextTarget::PatternSlot(instance)
            } else {
                match silk_f_hit_at(self.silk_f, world.0, world.1, tol) {
                    Some(idx) => FootprintContextTarget::SilkF(idx),
                    None => FootprintContextTarget::Empty,
                }
            };
            return Some(
                canvas::Action::publish(LibraryMessage::EditorEvent {
                    library_path: self.address.library_path.clone(),
                    table: self.address.table.clone(),
                    row_id: self.address.row_id,
                    msg: EditorMsg::Footprint(FootprintEditorMsg::ShowContextMenu {
                        x: screen_x,
                        y: screen_y,
                        target,
                    }),
                })
                .and_capture(),
            );
        }
        None
    }

    /// Left release — take the drag, dispatch by its kind (round-pad
    /// resize / sketch-point / empty-or-tool / pad-drag settle).
    fn on_primary_released(
        &self,
        cstate: &mut FootprintCanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        // Original: `if *button == Left && let Some(drag) =
        // cstate.drag.take() { … }` — kept as an `if let` (not a
        // `let … else` early return) so the drag `take()` and the
        // subsequent field mutations match the pre-split control flow.
        if let Some(drag) = cstate.drag.take() {
            // v0.27 — round-pad resize drag releases here; the
            // CursorMoved handler streamed the resize per tick, release
            // just clears.
            if cstate.round_resize_drag.take().is_some() {
                self.cache.clear();
                return Some(canvas::Action::request_redraw());
            }
            // v0.16 — sketch-Point drag releases here; CursorMoved
            // streamed FootprintSketchMovePoint per tick, release just
            // ends it.
            if drag.sketch_point.is_some() {
                self.cache.clear();
                return Some(canvas::Action::request_redraw());
            }
            if drag.pad_idx == usize::MAX {
                return self.released_empty_or_tool(cstate, &drag, bounds, cursor);
            }
            if drag.moved {
                // Final pad-drag move position is already published per
                // CursorMoved tick — release clears the cache and asks
                // for the frame that settles it (#3968).
                self.cache.clear();
                return Some(canvas::Action::request_redraw());
            } else {
                return self.released_on_group_pad(&drag);
            }
        }
        None
    }

    // ---- Cursor moved -----------------------------------------------

    pub(in crate::library::editor::footprint::canvas) fn on_cursor_moved(
        &self,
        cstate: &mut FootprintCanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if cstate.middle_zoom.is_some() {
            return Some(self.on_middle_zoom_moved(cstate, bounds, cursor));
        }
        let cursor_pos = cursor.position_in(bounds)?;
        if let Some(action) = self.pan_on_cursor_moved(cstate, cursor_pos) {
            return Some(action);
        }
        self.track_pointer(cstate, cursor_pos)
    }

    /// The pointer is at `cursor_pos`: drive a drag in flight, or the hover.
    pub(in crate::library::editor::footprint::canvas) fn track_pointer(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        let world = self.pointer_move_world(cstate, cursor_pos);
        if let Some(a) = self.try_round_resize_tick(cstate, world) {
            return Some(a);
        }
        if let Some(a) = self.on_pointer_drag_tick(cstate, cursor_pos, world) {
            return Some(a);
        }
        self.cursor_move_cache_and_hover(world, cstate.scale, [cstate.offset.x, cstate.offset.y])
    }

    /// v0.18.8 / v0.27 — resolve the move-tick world position. Select
    /// tools read the raw cursor EXCEPT while a drag is in flight
    /// (edge-resize should respect Snap Options). A drag snaps the grabbed
    /// object's anchor, the cursor less the grab offset, and returns it.
    pub(in crate::library::editor::footprint::canvas) fn pointer_move_world(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
    ) -> (f64, f64) {
        let raw_world = cstate.screen_to_world(cursor_pos);
        use crate::library::editor::footprint::state::{EditorMode, PadsTool, SketchTool};
        let select_mode_tick = (matches!(self.state.mode, EditorMode::Sketch)
            && self.state.active_tool == SketchTool::Select)
            || (matches!(self.state.mode, EditorMode::Normal)
                && self.state.pads_tool == PadsTool::Select);
        let object_drag = cstate.drag.filter(|d| {
            d.sketch_line.is_some() || d.sketch_point.is_some() || d.pad_idx != usize::MAX
        });
        if select_mode_tick && object_drag.is_none() {
            cstate.last_snap = None;
            raw_world
        } else {
            let target = object_drag.map_or(raw_world, |d| {
                (
                    raw_world.0 - d.grab_offset_mm.0,
                    raw_world.1 - d.grab_offset_mm.1,
                )
            });
            // A whole-pad drag must NOT snap the cursor to sketch
            // Points. A sketch-profile pad carries its outline as
            // sketch geometry that moves WITH the pad, so those Points
            // sit right under the cursor mid-drag; snapping to them
            // makes the cursor lock onto the pad's own outline for a
            // tick and jump — a visible flicker. Grid / pad snapping
            // via `snap_cursor` still applies. Sketch-point and
            // sketch-line drags keep vertex snapping (that's the whole
            // point of dragging a vertex).
            let pad_drag = object_drag.is_some_and(|d| {
                d.pad_idx != usize::MAX && d.sketch_point.is_none() && d.sketch_line.is_none()
            });
            let point_hit = if pad_drag {
                None
            } else {
                let carried = self.dragged_points(object_drag);
                sketch_snap_except(self.sketch, cstate, target, &carried)
            };
            let infer = self.snap_infers(cstate);
            let moving = object_drag
                .filter(|_| pad_drag)
                .map(|d| (d.pad_idx, d.with_selection));
            let result = snap::snap_cursor_among(
                target,
                self.sketch,
                self.state,
                self.content,
                point_hit,
                infer,
                Some(self.object_targets(moving)),
            );
            cstate.last_snap = Some(result);
            result.pos
        }
    }

    /// v0.27 — round-pad diameter handle drag tick.
    fn try_round_resize_tick(
        &self,
        cstate: &FootprintCanvasState,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        if let Some(pad_idx) = cstate.round_resize_drag {
            let centre = self.content.pads.get(pad_idx).map(|p| p.position_mm);
            if let Some(centre) = centre {
                let dx_mm = world.0 - centre.0;
                let dy_mm = world.1 - centre.1;
                let r_mm = (dx_mm * dx_mm + dy_mm * dy_mm).sqrt();
                let diameter_mm = (2.0 * r_mm).max(0.05);
                self.cache.clear();
                return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                    library_path: self.address.library_path.clone(),
                    table: self.address.table.clone(),
                    row_id: self.address.row_id,
                    msg: EditorMsg::Footprint(FootprintEditorMsg::SketchResizeRoundPad {
                        pad_idx,
                        diameter_mm,
                    }),
                }));
            }
        }
        None
    }

    /// Generic pad / sketch-point / sketch-line drag tick — updates the
    /// drag-moved threshold, keeps the rubber-band endpoint in sync,
    /// and publishes the per-tick move message.
    fn on_pointer_drag_tick(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        // Kept as `if let Some(drag) = cstate.drag.as_mut()` (not a
        // `let … else` early return) so it matches the pre-split
        // control flow exactly.
        if let Some(drag) = cstate.drag.as_mut() {
            let dx = (cursor_pos.x - drag.press_screen.x).abs();
            let dy = (cursor_pos.y - drag.press_screen.y).abs();
            if !drag.moved && dx.max(dy) >= DRAG_THRESHOLD_PX {
                drag.moved = true;
            }
            // v0.26-I — keep the box-select endpoint in lock-step with
            // the cursor so the draw pass paints a live rubber band.
            if cstate.box_select_anchor_screen.is_some() {
                cstate.box_select_current_screen = Some(cursor_pos);
                self.cache.clear();
            }
            // v0.16 — sketch Point drag tick.
            if drag.moved
                && let Some(point_id) = drag.sketch_point
            {
                return self.drag_tick_point(drag, point_id, world);
            }
            // v0.27 — Line drag tick (translate both endpoints).
            if drag.moved
                && let Some(line_id) = drag.sketch_line
                && let Some(sketch_ref) = self.sketch
            {
                return self.drag_tick_line(drag, line_id, sketch_ref, world);
            }
            if drag.moved && drag.pad_idx != usize::MAX {
                // `world` is already the pad's snapped centre.
                return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                    library_path: self.address.library_path.clone(),
                    table: self.address.table.clone(),
                    row_id: self.address.row_id,
                    msg: EditorMsg::Footprint(FootprintEditorMsg::MovePad {
                        idx: drag.pad_idx,
                        x_mm: world.0,
                        y_mm: world.1,
                        with_selection: drag.with_selection,
                    }),
                }));
            }
        }
        None
    }

    /// Sketch Point drag tick — per-tick delta since the last tick.
    fn drag_tick_point(
        &self,
        drag: &mut DragState,
        point_id: signex_sketch::id::SketchEntityId,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        let dx_mm = world.0 - drag.last_world.0;
        let dy_mm = world.1 - drag.last_world.1;
        drag.last_world = world;
        if is_no_motion(dx_mm, dy_mm) {
            return None;
        }
        self.cache.clear();
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::SketchMovePoint {
                id: point_id,
                dx: dx_mm,
                dy: dy_mm,
            }),
        }))
    }

    /// Sketch Line drag tick — the cursor delta is projected onto the
    /// line's perpendicular so an edge only pushes in its natural
    /// resize direction (Fusion-style).
    fn drag_tick_line(
        &self,
        drag: &mut DragState,
        line_id: signex_sketch::id::SketchEntityId,
        sketch_ref: &signex_sketch::SketchData,
        world: (f64, f64),
    ) -> Option<canvas::Action<LibraryMessage>> {
        let raw_dx = world.0 - drag.last_world.0;
        let raw_dy = world.1 - drag.last_world.1;
        // Resolve the line's current direction. Falls back to the raw
        // delta if the lookup fails (entity vanished mid-drag, etc.).
        let endpoints = sketch_ref
            .entities
            .iter()
            .find(|e| e.id == line_id)
            .and_then(|e| match e.kind {
                signex_sketch::entity::EntityKind::Line { start, end } => Some((start, end)),
                _ => None,
            });
        let pos_of = |id: signex_sketch::id::SketchEntityId| -> Option<(f64, f64)> {
            if let Some(solve) = self.content.last_solve.as_ref()
                && let Some(p) = signex_sketch::solver::state::point_xy(
                    id,
                    &solve.result.state,
                    &solve.result.index,
                    sketch_ref,
                )
            {
                return Some(p);
            }
            sketch_ref
                .entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| match e.kind {
                    signex_sketch::entity::EntityKind::Point { x, y } => Some((x, y)),
                    _ => None,
                })
        };
        let (dx_mm, dy_mm) = match endpoints.and_then(|(s, e)| pos_of(s).zip(pos_of(e))) {
            Some(((ax, ay), (bx, by))) => {
                let lx = bx - ax;
                let ly = by - ay;
                let llen = (lx * lx + ly * ly).sqrt();
                if llen <= 1e-9 {
                    (raw_dx, raw_dy)
                } else {
                    // Unit perpendicular (rotate tangent +90°):
                    // (-ly, lx)/llen.
                    let nx = -ly / llen;
                    let ny = lx / llen;
                    let proj = raw_dx * nx + raw_dy * ny;
                    (proj * nx, proj * ny)
                }
            }
            None => (raw_dx, raw_dy),
        };
        // Advance last_world by the CONSTRAINED delta so the cursor's
        // parallel motion accumulates.
        drag.last_world = (drag.last_world.0 + dx_mm, drag.last_world.1 + dy_mm);
        if is_no_motion(dx_mm, dy_mm) {
            return None;
        }
        self.cache.clear();
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::SketchMoveLine {
                id: line_id,
                dx: dx_mm,
                dy: dy_mm,
            }),
        }))
    }

    /// Cursor-move tail — clear the cache for the tools whose ghost
    /// preview tracks the cursor, then publish the footer readout.
    fn cursor_move_cache_and_hover(
        &self,
        world: (f64, f64),
        px_per_mm: f32,
        offset_px: [f32; 2],
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::{EditorMode, PadsTool, ToolPending};
        let in_sketch_with_anchor = matches!(self.state.mode, EditorMode::Sketch)
            && !matches!(self.state.tool_pending, ToolPending::Idle);
        let in_pads_place = matches!(self.state.mode, EditorMode::Normal)
            && matches!(
                self.state.pads_tool,
                PadsTool::PlacePad | PadsTool::PlaceVia
            );
        // v0.14 — Place Text Frame redraws on every cursor tick while
        // armed so the drag-rect ghost tracks the live cursor.
        let in_text_frame_place = matches!(self.state.mode, EditorMode::Normal)
            && self.state.pads_tool == PadsTool::PlaceTextFrame;
        // v0.27 — re-render lasso ghost as the cursor moves.
        let in_lasso = self.state.lasso_mode_active && !self.state.lasso_vertices.is_empty();
        let in_touching_line =
            self.state.touching_line_active && self.state.touching_line_first.is_some();
        // v0.27 — Sketch mode also redraws every cursor tick so the
        // custom crosshair tracks the cursor smoothly.
        let in_sketch_mode_for_cursor = matches!(self.state.mode, EditorMode::Sketch);
        // Renumber Pads redraws the "next: N" tag and the target outline.
        let in_renumber = self.state.renumber.is_some();
        if in_sketch_with_anchor
            || in_renumber
            || in_pads_place
            || in_text_frame_place
            || in_lasso
            || in_touching_line
            || in_sketch_mode_for_cursor
        {
            self.cache.clear();
        }

        // Background hover — push the cursor position so the footer
        // readout updates.
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::CursorAt {
                x_mm: world.0,
                y_mm: world.1,
                px_per_mm,
                offset_px,
            }),
        }))
    }
}

/// A sketch-drag tick that moves nothing (cursor motion along a line's own
/// direction projects to zero) is not an edit: no message, no undo step.
fn is_no_motion(dx_mm: f64, dy_mm: f64) -> bool {
    const NO_MOTION_MM: f64 = 1e-12;
    dx_mm.abs() <= NO_MOTION_MM && dy_mm.abs() <= NO_MOTION_MM
}
