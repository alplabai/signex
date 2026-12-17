//! Left-release commit arms — box-select rubber-band commit, Place
//! Text Frame commit, the not-moved click-add tool dispatch (sketch
//! click / place pad / via / hole / string / track / arc / polygon)
//! and empty-canvas selection clear.
//!
//! Split out of `tools.rs` to keep each input file under the
//! file-size cap. Behaviour is byte-identical to the original
//! `Program::update` left-release branch — same order, same
//! conditions, same `Action::publish` sites.

use iced::mouse;
use iced::widget::canvas;
use iced::{Point, Rectangle};

use crate::library::editor::footprint::snap::{self, SketchInference};
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};

use super::super::hit_test::{sketch_glyph_at, sketch_hit_other, sketch_snap};
use super::super::{DragState, FootprintCanvas, FootprintCanvasState};

impl FootprintCanvas<'_> {
    /// A bare click (no drag) on a pad of a multi-pad selection: the press
    /// kept the selection for a drag, so the click now selects that pad
    /// alone (#2726). `None` when Ctrl/Cmd or Shift was held at the press,
    /// which edited the selection then, even if the key is up by now.
    pub(in crate::library::editor::footprint::canvas) fn released_on_group_pad(
        &self,
        drag: &DragState,
    ) -> Option<canvas::Action<LibraryMessage>> {
        let modifiers = drag.press_modifiers;
        let pad_idx = drag.pad_idx;
        let selected = self.state.selected_pad_indices(self.content);
        if modifiers.command()
            || modifiers.shift()
            || selected.len() < 2
            || !selected.contains(&pad_idx)
        {
            return None;
        }
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::SelectPad(Some(pad_idx))),
        }))
    }

    /// A right-click that did not pan, in sketch mode with the Select tool
    /// (mockup row 188): on a constraint glyph or value it opens the constraint menu,
    /// on a pattern glyph or value the pattern menu, at the click. `None`
    /// anywhere else, so the footprint context menu opens as before.
    pub(in crate::library::editor::footprint::canvas) fn released_secondary_on_glyph(
        &self,
        cstate: &FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use super::super::glyph_layout::GlyphTarget;
        use crate::library::editor::footprint::sketch_mode::SketchCanvasMsg;
        use crate::library::editor::footprint::state::{EditorMode, SketchTool};
        if self.state.mode != EditorMode::Sketch || self.state.active_tool != SketchTool::Select {
            return None;
        }
        let glyph = sketch_glyph_at(self.sketch, self.state, self.content, cstate, cursor_pos)?;
        let (x, y) = (cursor_pos.x, cursor_pos.y);
        let msg = match glyph.target {
            GlyphTarget::Constraint(constraint) => {
                SketchCanvasMsg::ConstraintMenuOpened { constraint, x, y }
            }
            GlyphTarget::Pattern(array) | GlyphTarget::PatternValue(array, _) => {
                SketchCanvasMsg::PatternMenuOpened { array, x, y }
            }
            // Right-click on an instance ring suppresses it, or restores it
            // when it is suppressed (mockup row 221); the same toggle a left
            // click makes, one undo step.
            GlyphTarget::Instance { array, i, j } => {
                SketchCanvasMsg::InstanceSuppressionToggled { array, i, j }
            }
        };
        self.cache.clear();
        Some(canvas::Action::publish(self.sketch_canvas_event(msg)).and_capture())
    }

    /// The `pad_idx == usize::MAX` left-release branch: a press that
    /// started on empty canvas. Either it moved (Text Frame commit /
    /// rubber-band select) or it was a click (sketch click-add / place
    /// tool / selection clear).
    pub(in crate::library::editor::footprint::canvas) fn released_empty_or_tool(
        &self,
        cstate: &mut FootprintCanvasState,
        drag: &DragState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if drag.moved {
            return self.released_moved_empty(cstate, drag, bounds, cursor);
        }
        // v0.13.1 Phase 6.3 — Sketch mode redirects empty-canvas
        // click-add to the Place Point sketch-tool path. Normal mode
        // keeps the existing FootprintAddPad behaviour.
        if matches!(
            self.state.mode,
            crate::library::editor::footprint::state::EditorMode::Sketch
        ) {
            return self.released_sketch_click(cstate, drag);
        }
        self.released_place_tools(cstate, drag)
    }

    /// Moved empty-canvas release — Place Text Frame commit, else the
    /// rubber-band box-select commit.
    fn released_moved_empty(
        &self,
        cstate: &mut FootprintCanvasState,
        drag: &DragState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<LibraryMessage>> {
        // v0.14 — Place Text Frame press-drag-release (item ③).
        // `grab_offset_mm` is the press-time world anchor; resolve the
        // release-time world position from the live cursor and commit
        // the min-corner + abs-delta box as a single message. A drag
        // that collapses to ~0 in either axis is a cancelled gesture,
        // not a degenerate frame.
        if self.state.pads_tool
            == crate::library::editor::footprint::state::PadsTool::PlaceTextFrame
        {
            let anchor = drag.grab_offset_mm;
            let release_world = cursor
                .position_in(bounds)
                .map(|p| self.pointer_move_world(cstate, p))
                .unwrap_or(anchor);
            let x_mm = anchor.0.min(release_world.0);
            let y_mm = anchor.1.min(release_world.1);
            let w_mm = (release_world.0 - anchor.0).abs();
            let h_mm = (release_world.1 - anchor.1).abs();
            self.cache.clear();
            if w_mm > 1e-3 && h_mm > 1e-3 {
                return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                    library_path: self.address.library_path.clone(),
                    table: self.address.table.clone(),
                    row_id: self.address.row_id,
                    msg: EditorMsg::Footprint(FootprintEditorMsg::AddTextFrame {
                        x_mm,
                        y_mm,
                        w_mm,
                        h_mm,
                    }),
                }));
            }
            // A collapsed frame: the preview drawn so far goes (#3968).
            return Some(canvas::Action::request_redraw());
        }
        // v0.26-I / v0.27 — empty-canvas drag with motion armed a
        // rubber-band on press; commit it now.
        if let (Some(a), Some(c)) = (
            cstate.box_select_anchor_screen.take(),
            cstate.box_select_current_screen.take(),
        ) {
            return self.released_box_select(cstate, a, c);
        }
        None
    }

    /// Rubber-band commit — derive the world-space rectangle from the
    /// press/current screen anchors, then pick sketch entities (Sketch
    /// mode) or pads (otherwise).
    fn released_box_select(
        &self,
        cstate: &FootprintCanvasState,
        a: Point,
        c: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::EditorMode;
        let world_a = cstate.screen_to_world(a);
        let world_c = cstate.screen_to_world(c);
        let (x0, x1) = if world_a.0 <= world_c.0 {
            (world_a.0, world_c.0)
        } else {
            (world_c.0, world_a.0)
        };
        let (y0, y1) = if world_a.1 <= world_c.1 {
            (world_a.1, world_c.1)
        } else {
            (world_c.1, world_a.1)
        };
        // v0.27 — Sketch-mode rubber-band: pick every entity whose
        // bbox is inside the rect.
        if matches!(self.state.mode, EditorMode::Sketch)
            && let Some(sketch) = self.sketch
        {
            return self.box_select_sketch(sketch, x0, y0, x1, y1);
        }
        self.box_select_pads(cstate, x0, y0, x1, y1)
    }

    /// Sketch-mode rubber-band picker — bbox per entity kind, pick
    /// every entity fully inside the rectangle.
    fn box_select_sketch(
        &self,
        sketch: &signex_sketch::SketchData,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use signex_sketch::entity::EntityKind;
        let resolve = |id: signex_sketch::id::SketchEntityId| -> Option<(f64, f64)> {
            sketch
                .entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| match e.kind {
                    EntityKind::Point { x, y } => Some((x, y)),
                    _ => None,
                })
        };
        let bbox_of = |e: &signex_sketch::entity::Entity| -> Option<(f64, f64, f64, f64)> {
            match e.kind {
                EntityKind::Point { x, y } => Some((x, y, x, y)),
                EntityKind::Line { start, end } => {
                    let s = resolve(start)?;
                    let f = resolve(end)?;
                    Some((s.0.min(f.0), s.1.min(f.1), s.0.max(f.0), s.1.max(f.1)))
                }
                EntityKind::Circle { center, radius } => {
                    let c = resolve(center)?;
                    Some((c.0 - radius, c.1 - radius, c.0 + radius, c.1 + radius))
                }
                EntityKind::Arc { center, start, .. } => {
                    let c = resolve(center)?;
                    let s = resolve(start)?;
                    let r = ((s.0 - c.0).powi(2) + (s.1 - c.1).powi(2)).sqrt();
                    Some((c.0 - r, c.1 - r, c.0 + r, c.1 + r))
                }
            }
        };
        let mut hits: Vec<signex_sketch::id::SketchEntityId> = Vec::new();
        for e in &sketch.entities {
            let Some((bx0, by0, bx1, by1)) = bbox_of(e) else {
                continue;
            };
            let fully_inside = bx0 >= x0 && bx1 <= x1 && by0 >= y0 && by1 <= y1;
            if fully_inside {
                hits.push(e.id);
            }
        }
        self.cache.clear();
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::SketchSelectMany(hits)),
        }))
    }

    /// Pads-mode rubber-band picker — honour the active-bar Selection
    /// mode (Inside / Touching / Outside) and combine with the current
    /// selection under Ctrl/Shift.
    fn box_select_pads(
        &self,
        cstate: &FootprintCanvasState,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::FpSelectionMode;
        // v0.27 — honour the active-bar Selection picker. Inside
        // (default): pad bbox fully inside rect. Touching: pad bbox
        // intersects rect. Outside: pad bbox fully outside.
        let mode = self.state.selection_mode_2d;
        // v0.27 — Altium-parity rubber-band multi-select. Collect
        // EVERY pad matching the active mode rather than breaking at
        // the first hit.
        let mut hits: Vec<usize> = Vec::new();
        for (idx, pad) in self.content.pads.iter().enumerate() {
            let (px0, py0, px1, py1) = pad.rotated_aabb_mm();
            let fully_inside = px0 >= x0 && px1 <= x1 && py0 >= y0 && py1 <= y1;
            let fully_outside = px1 < x0 || px0 > x1 || py1 < y0 || py0 > y1;
            let touching = !fully_outside;
            let keep = match mode {
                FpSelectionMode::Inside => fully_inside,
                FpSelectionMode::Touching => touching,
                FpSelectionMode::Outside => fully_outside,
            };
            if keep {
                hits.push(idx);
            }
        }
        // v0.27 — Ctrl/Shift modifier on release combines the
        // rubber-band hits with the existing selection. Ctrl toggles
        // each hit in/out; Shift unions; no modifier replaces.
        let cmd = cstate.current_modifiers.command();
        let shift = cstate.current_modifiers.shift();
        let mut pads: Vec<usize> = self.state.selected_pad.into_iter().collect();
        pads.extend(self.state.selected_pads_extra.iter().copied());
        let combined = combine_box_hits(pads, hits, cmd, shift);
        // #3133: the graphics on other layers the box takes, combined the
        // same way. A footprint with none keeps the plain pad selection.
        let layer_hits = self.layer_graphics_in_box(mode, (x0, y0, x1, y1));
        let msg = if layer_hits.is_empty() && self.state.selected_layer_graphics.is_empty() {
            FootprintEditorMsg::SelectPads(combined)
        } else {
            let selected = self.state.selected_layer_graphics.clone();
            FootprintEditorMsg::SelectBoxed {
                pads: combined,
                layer_graphics: combine_box_hits(selected, layer_hits, cmd, shift),
            }
        };
        self.cache.clear();
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(msg),
        }))
    }

    /// Sketch-mode empty-canvas click-add — route to the active sketch
    /// tool (Select / Point / Line / … multi-click gestures), honouring
    /// TAB placement-pause.
    fn released_sketch_click(
        &self,
        cstate: &FootprintCanvasState,
        drag: &DragState,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::SketchTool;
        let click_world = drag.grab_offset_mm;
        let snap_id = sketch_snap(self.sketch, cstate, click_world);
        // v0.13.3 — also try to hit-test Lines / Arcs / Circles (not
        // just snap-to-Point) for the Select tool.
        let select_id = snap_id.or_else(|| sketch_hit_other(self.sketch, cstate, click_world));
        // v0.16.1 — TAB pause/resume also applies to sketch placement
        // tools. While paused, suppress click-publish for non-Select
        // tools. Select-tool clicks still resolve.
        if self.state.placement_paused && self.state.active_tool != SketchTool::Select {
            return None;
        }
        // mockup row 188 — the constraint the press's snap infers, `Off` under Ctrl.
        // An inferring click mints its own Point and the constraint ties it
        // to the curve, so it reuses no Point.
        let inference = snap::click_inference(
            cstate.last_snap,
            click_world,
            self.sketch,
            self.state,
            self.content,
            cstate.current_modifiers.command(),
        );
        // A drawing click lands where its snap showed: a grid or axis
        // position that merely lies near a Point does not reuse it.
        let snapped_off_point = self.state.active_tool.is_drawing()
            && cstate.last_snap.is_some_and(|s| {
                (s.pos.0 - click_world.0).abs() < 1e-9
                    && (s.pos.1 - click_world.1).abs() < 1e-9
                    && !matches!(s.kind, snap::SnapKind::Point(_))
            });
        let snap_id = match inference {
            Some(SketchInference::Off) | None if !snapped_off_point => snap_id,
            _ => None,
        };
        // An armed centre pick never gets here: its press took the click
        // (`try_centre_pick`).
        let msg = match self.state.active_tool {
            SketchTool::Select => {
                EditorMsg::Footprint(FootprintEditorMsg::SketchSelect {
                    id: select_id,
                    shift: false,
                })
            }
            // #361 — Drag Track End arms its endpoint grab on PRESS
            // (`try_drag_track_end_grab`); a release reaching here means
            // the press missed every line, so an un-moved empty click is
            // a no-op — it never places geometry.
            SketchTool::DragTrackEnd => return None,
            SketchTool::Point => EditorMsg::Footprint(match inference {
                Some(inference) => FootprintEditorMsg::SketchPlacePointInferred {
                    x_mm: click_world.0,
                    y_mm: click_world.1,
                    inference,
                },
                None => FootprintEditorMsg::SketchPlacePoint {
                    x_mm: click_world.0,
                    y_mm: click_world.1,
                },
            }),
            SketchTool::Line
            | SketchTool::Slot
            | SketchTool::Polygon
            | SketchTool::Rectangle
            | SketchTool::RoundedRectangle
            | SketchTool::Circle
            | SketchTool::Arc
            | SketchTool::EdgeArc
            | SketchTool::Mirror
            | SketchTool::Offset
            | SketchTool::RectPattern
            | SketchTool::CircularPattern
            | SketchTool::TangentArc
            | SketchTool::Fillet
            | SketchTool::Trim
            | SketchTool::Chamfer
            | SketchTool::Extend
            | SketchTool::LinearPattern
            // #372 — Break Track routes its single click through the
            // same SketchToolClick path as Trim; the dispatcher's edit
            // arm hit-tests the Line and hands off to `split_line`.
            | SketchTool::BreakTrack => EditorMsg::Footprint(match inference {
                Some(inference) => FootprintEditorMsg::SketchToolClickInferred {
                    x_mm: click_world.0,
                    y_mm: click_world.1,
                    snap_id,
                    inference,
                },
                None => FootprintEditorMsg::SketchToolClick {
                    x_mm: click_world.0,
                    y_mm: click_world.1,
                    snap_id,
                },
            }),
        };
        Some(canvas::Action::publish(LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg,
        }))
    }

    /// Pads-mode empty-canvas click — place pad / via / hole / string /
    /// track / arc / polygon / region (gated on `placement_paused`) or,
    /// for the Select tool, clear the current selection.
    fn released_place_tools(
        &self,
        cstate: &mut FootprintCanvasState,
        drag: &DragState,
    ) -> Option<canvas::Action<LibraryMessage>> {
        use crate::library::editor::footprint::state::PadsTool;
        // v0.15 / v0.16.1 — gate empty-click pad-add on
        // PadsTool::PlacePad and `placement_paused`.
        if self.state.pads_tool == PadsTool::PlacePad && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::AddPad {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.27 — PlaceVia drops a canonical via via a dedicated
        // dispatcher path.
        if self.state.pads_tool == PadsTool::PlaceVia && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::AddVia {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.18.12 — Place Hole drops a non-plated through hole.
        if self.state.pads_tool == PadsTool::PlaceHole && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::AddHole {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.18.15 — Place String drops a silk-layer text label.
        if self.state.pads_tool == PadsTool::PlaceString && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::AddText {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.18.15.1 — Place Track is a 2-click gesture; the
        // dispatcher uses `state.track_first` to decide start vs
        // commit.
        if self.state.pads_tool == PadsTool::PlaceTrack && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::TrackClick {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.18.15.3 — Place Arc is a 3-click gesture (centre / radius
        // / sweep); the dispatcher reads `state.place_arc_pending`.
        if self.state.pads_tool == PadsTool::PlaceArc && !self.state.placement_paused {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::ArcClick {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.18.15.4 / v0.18.17 — Place Polygon and Place Region share
        // the same gesture; the dispatcher reads `pads_tool` at commit
        // time to decide `filled`.
        if (self.state.pads_tool == PadsTool::PlacePolygon
            || self.state.pads_tool == PadsTool::PlaceRegion)
            && !self.state.placement_paused
        {
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::PolygonClick {
                    x_mm: drag.grab_offset_mm.0,
                    y_mm: drag.grab_offset_mm.1,
                }),
            }));
        }
        // v0.20 — Select tool: empty-area left-click clears the
        // current selection. Only fires for the Select tool.
        if self.state.pads_tool == PadsTool::Select {
            // Clean the box-select arming we set on press — an
            // un-moved click stays a click, not a rubber band.
            cstate.box_select_anchor_screen = None;
            cstate.box_select_current_screen = None;
            return Some(canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::SelectPad(None)),
            }));
        }
        None
    }
}

/// A box selection's `hits` against the `selected` entries: Ctrl toggles
/// each hit in or out, Shift adds them, no modifier replaces.
fn combine_box_hits(
    mut selected: Vec<usize>,
    hits: Vec<usize>,
    cmd: bool,
    shift: bool,
) -> Vec<usize> {
    if !cmd && !shift {
        return hits;
    }
    for h in hits {
        match selected.iter().position(|i| *i == h) {
            Some(p) if cmd => {
                selected.remove(p);
            }
            Some(_) => {}
            None => selected.push(h),
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use iced::event::Event;
    use iced::widget::canvas;
    use iced::{Color, Point, Rectangle, Size, mouse};

    use super::super::super::{FootprintCanvas, FootprintCanvasState};
    use crate::library::editor::footprint::state::{
        EditorMode, FootprintContextTarget, FootprintEditorState,
    };
    use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
    use crate::library::state::EditorAddress;

    /// What a right press and release, unmoved, on empty canvas publishes in
    /// `mode` with the Select tool.
    fn right_click_on_empty_canvas(mode: EditorMode) -> Option<FootprintEditorMsg> {
        let mut state = FootprintEditorState::empty();
        let content = crate::library::editor::footprint::state::FootprintContent::empty();
        state.mode = mode;
        let sketch = signex_sketch::SketchData::default();
        let cache = canvas::Cache::new();
        let fpc = FootprintCanvas {
            state: &state,
            content: &content,
            address: EditorAddress::new(
                std::path::PathBuf::from("/tmp/lib.snxlib"),
                "footprints".to_string(),
                signex_library::RowId::new(),
            ),
            bg_color: Color::WHITE,
            grid_color: Color::BLACK,
            cache: &cache,
            sketch: Some(&sketch),
            silk_f: &[],
            silk_b: &[],
            generated_silk: &[],
            layer_graphics: &[],
            zoom_step: 1.1,
            trackpad_pan: false,
            wheel_mode: Default::default(),
            mirror_card: None,
            body_3d: None,
            grid_visible: true,
        };
        let mut cstate = FootprintCanvasState::with_view(20.0, Point::new(400.0, 300.0));
        let bounds = Rectangle::new(Point::new(5.0, 7.0), Size::new(800.0, 600.0));
        let at = Point::new(205.0, 107.0);
        let cursor = mouse::Cursor::Available(at);
        let right = mouse::Button::Right;
        // The whole event path a click takes: a first event lets the camera
        // settle (a resize refit consumes its tick), then the press and the
        // release.
        let mut send =
            |event: Event| canvas::Program::update(&fpc, &mut cstate, &event, bounds, cursor);
        let _ = send(Event::Mouse(mouse::Event::CursorMoved { position: at }));
        let pressed = send(Event::Mouse(mouse::Event::ButtonPressed(right)));
        assert!(pressed.is_some(), "the press starts the pan");
        let released = send(Event::Mouse(mouse::Event::ButtonReleased(right)))?;
        match released.into_inner().0? {
            LibraryMessage::EditorEvent {
                msg: EditorMsg::Footprint(msg),
                ..
            } => Some(msg),
            other => panic!("unexpected message {other:?}"),
        }
    }

    /// #2599: in Sketch mode a right-click on empty canvas opens the same
    /// empty-canvas menu as in Pads mode, at the click.
    #[test]
    fn a_sketch_mode_right_click_on_empty_canvas_opens_the_canvas_menu() {
        for mode in [EditorMode::Normal, EditorMode::Sketch] {
            match right_click_on_empty_canvas(mode) {
                Some(FootprintEditorMsg::ShowContextMenu { x, y, target }) => {
                    assert_eq!(target, FootprintContextTarget::Empty, "{mode:?}");
                    assert_eq!((x, y), (205.0, 107.0), "{mode:?}");
                }
                other => panic!("{mode:?}: no canvas menu, got {other:?}"),
            }
        }
    }
}
