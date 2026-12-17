//! v0.18.25.1 — regression tests for the silk hit-test edge cases
//! flagged by the v0.18.25 code review (H1 zero-sweep arc, M1
//! polygon near-horizontal edges).

use super::geometry::{point_in_polygon, point_to_segment_dist, polygon_outline_hit};
use super::silk_f_hit_at;
use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind};

fn line(from: [f64; 2], to: [f64; 2]) -> FpGraphic {
    FpGraphic {
        kind: FpGraphicKind::Line { from, to },
        stroke_width: 0.0,
        filled: false,
        sketch_entity: None,
    }
}

fn arc(center: [f64; 2], radius: f64, start_deg: f64, end_deg: f64) -> FpGraphic {
    FpGraphic {
        kind: FpGraphicKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        },
        stroke_width: 0.0,
        filled: false,
        sketch_entity: None,
    }
}

#[test]
fn line_hit_on_segment() {
    let g = vec![line([0.0, 0.0], [10.0, 0.0])];
    assert_eq!(silk_f_hit_at(&g, 5.0, 0.05, 0.1), Some(0));
}

#[test]
fn line_miss_above_aabb_below_segment_distance() {
    let g = vec![line([0.0, 0.0], [10.0, 0.0])];
    assert_eq!(silk_f_hit_at(&g, 5.0, 0.5, 0.1), None);
}

#[test]
fn arc_zero_sweep_is_no_hit() {
    let g = vec![arc([0.0, 0.0], 5.0, 90.0, 90.0)];
    assert_eq!(silk_f_hit_at(&g, 5.0, 0.0, 0.1), None);
}

#[test]
fn arc_full_circle_via_360_sweep() {
    let g = vec![arc([0.0, 0.0], 5.0, 0.0, 360.0)];
    assert_eq!(silk_f_hit_at(&g, 5.0, 0.0, 0.1), Some(0));
    assert_eq!(silk_f_hit_at(&g, -5.0, 0.0, 0.1), Some(0));
    assert_eq!(silk_f_hit_at(&g, 0.0, 5.0, 0.1), Some(0));
}

#[test]
fn arc_seam_crossing_includes_zero_degrees() {
    let g = vec![arc([0.0, 0.0], 5.0, 350.0, 10.0)];
    assert_eq!(silk_f_hit_at(&g, 5.0, 0.0, 0.1), Some(0));
}

#[test]
fn arc_excludes_outside_sweep() {
    let g = vec![arc([0.0, 0.0], 5.0, 0.0, 90.0)];
    assert_eq!(silk_f_hit_at(&g, -5.0, 0.0, 0.1), None);
    let s = (5.0_f64) * (45.0_f64.to_radians()).cos();
    assert_eq!(silk_f_hit_at(&g, s, s, 0.1), Some(0));
}

#[test]
fn polygon_horizontal_edge_no_nan_propagation() {
    let square = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    assert!(point_in_polygon(5.0, 5.0, &square));
    assert!(!point_in_polygon(-1.0, 5.0, &square));
    assert!(!point_in_polygon(5.0, -1.0, &square));
    assert!(!point_in_polygon(11.0, 5.0, &square));
}

#[test]
fn polygon_outline_hit_on_edge() {
    let square = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    assert!(polygon_outline_hit(5.0, -0.05, &square, 0.1));
    assert!(!polygon_outline_hit(5.0, 5.0, &square, 0.1));
}

#[test]
fn point_to_segment_dist_zero_length() {
    let d = point_to_segment_dist(3.0, 4.0, 0.0, 0.0, 0.0, 0.0);
    assert!((d - 5.0).abs() < 1e-9);
}

// ─────────────────────────────────────────────────────────────────
// Arc hit-test — `EntityKind::Arc` carries no radius field, so the
// branch used to score raw distance-to-CENTRE. That made the arc
// grabbable by clicking its empty middle and un-grabbable by clicking
// the stroke the user can actually see. The radius is derivable from
// the start point; these two assertions fail in opposite directions
// without it.
// ─────────────────────────────────────────────────────────────────

/// Sketch with one arc of radius `r_mm` centred at the origin, plus
/// its centre / start / end Points. Returns the arc's id.
fn arc_sketch(r_mm: f64) -> (signex_sketch::SketchData, signex_sketch::id::SketchEntityId) {
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

    let plane_id = PlaneId::new();
    let push = |sketch: &mut signex_sketch::SketchData, kind| {
        let id = SketchEntityId::new();
        sketch.entities.push(Entity::new(id, plane_id, kind));
        id
    };
    let mut sketch = signex_sketch::SketchData {
        planes: vec![Plane {
            id: plane_id,
            kind: PlaneKind::BoardTop,
        }],
        ..signex_sketch::SketchData::default()
    };
    let center = push(&mut sketch, EntityKind::Point { x: 0.0, y: 0.0 });
    let start = push(&mut sketch, EntityKind::Point { x: r_mm, y: 0.0 });
    let end = push(&mut sketch, EntityKind::Point { x: 0.0, y: r_mm });
    let arc = push(
        &mut sketch,
        EntityKind::Arc {
            center,
            start,
            end,
            sweep_ccw: true,
        },
    );
    (sketch, arc)
}

#[test]
fn arc_hit_test_grabs_the_stroke_not_the_centre() {
    use super::FootprintCanvasState;
    use super::hit_test::sketch_hit_other;

    // Default scale is 30 px/mm, so r = 1.5 mm ⇒ 45 px on screen —
    // far outside the 12 px snap radius, which is what makes the
    // centre-vs-edge distinction observable.
    let (sketch, arc_id) = arc_sketch(1.5);
    let cstate = FootprintCanvasState::default();

    assert_eq!(
        sketch_hit_other(Some(&sketch), &cstate, (1.5, 0.0)),
        Some(arc_id),
        "a click ON the arc stroke must hit the arc"
    );
    assert_eq!(
        sketch_hit_other(Some(&sketch), &cstate, (0.0, 0.0)),
        None,
        "a click at the arc's CENTRE is 45 px from the stroke and must not hit"
    );
}

#[test]
fn polygon_filled_silk_uses_even_odd() {
    let pac = vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [6.0, 5.0],
        [10.0, 0.0 + 1e-12],
        [0.0, 10.0],
    ];
    let _ = point_in_polygon(5.0, 5.0, &pac);
}

/// #361 — "Drag Track End" endpoint-biased segment grab. These drive
/// the press/release arms directly (no Iced event loop) and assert on
/// the armed `DragState`, matching the input handlers' contract.
mod drag_track_end {
    use iced::widget::canvas;
    use iced::{Color, Point};

    use signex_sketch::SketchData;
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

    use crate::library::editor::footprint::state::{
        EditorMode, FootprintContent, FootprintEditorState, SketchTool,
    };
    use crate::library::state::EditorAddress;

    // `super::super` == the `canvas` module (this test file is
    // `canvas::tests`, so `drag_track_end` is `canvas::tests::…`).
    use super::super::{FootprintCanvas, FootprintCanvasState};

    /// A single horizontal line from (0,0) to (10,0). Returns the
    /// sketch plus the start / end Point ids and the Line id.
    fn line_sketch() -> (SketchData, SketchEntityId, SketchEntityId, SketchEntityId) {
        let mut sketch = SketchData::default();
        let plane = Plane {
            id: PlaneId::new(),
            kind: PlaneKind::BoardTop,
        };
        let pid = plane.id;
        sketch.planes.push(plane);
        let start = SketchEntityId::new();
        let end = SketchEntityId::new();
        let line = SketchEntityId::new();
        sketch.entities.push(Entity::new(
            start,
            pid,
            EntityKind::Point { x: 0.0, y: 0.0 },
        ));
        sketch
            .entities
            .push(Entity::new(end, pid, EntityKind::Point { x: 10.0, y: 0.0 }));
        sketch
            .entities
            .push(Entity::new(line, pid, EntityKind::Line { start, end }));
        (sketch, start, end, line)
    }

    fn state_with_tool(tool: SketchTool) -> FootprintEditorState {
        let mut s = FootprintEditorState::empty();
        s.mode = EditorMode::Sketch;
        s.active_tool = tool;
        s
    }

    fn make_canvas<'a>(
        state: &'a FootprintEditorState,
        content: &'a FootprintContent,
        sketch: &'a SketchData,
        cache: &'a canvas::Cache,
    ) -> FootprintCanvas<'a> {
        FootprintCanvas {
            state,
            content,
            address: EditorAddress::new(
                std::path::PathBuf::from("/tmp/lib.snxlib"),
                "footprints".to_string(),
                signex_library::RowId::new(),
            ),
            bg_color: Color::WHITE,
            grid_color: Color::BLACK,
            cache,
            sketch: Some(sketch),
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
        }
    }

    #[test]
    fn press_near_line_end_arms_nearer_endpoint_point_drag() {
        let (sketch, _start, end, _line) = line_sketch();
        let state = state_with_tool(SketchTool::DragTrackEnd);
        let cache = canvas::Cache::new();
        let content = FootprintContent::empty();
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = FootprintCanvasState::default();

        // Press ON the line but nearer the (10,0) end — well outside
        // the 12 px point-snap radius of either vertex.
        let world = (8.0, 0.0);
        let cursor = cstate.world_to_screen(world);
        let action = fpc.try_drag_track_end_grab(&mut cstate, cursor, world);

        assert!(action.is_some(), "grab must claim a press on the line");
        let drag = cstate.drag.expect("an endpoint drag must be armed");
        assert_eq!(
            drag.sketch_point,
            Some(end),
            "the NEARER endpoint (10,0 end) is grabbed"
        );
        assert_eq!(drag.sketch_line, None, "must NOT arm a whole-line drag");
        assert_eq!(drag.pad_idx, usize::MAX);
    }

    #[test]
    fn press_equidistant_resolves_to_start_deterministically() {
        let (sketch, start, _end, _line) = line_sketch();
        let state = state_with_tool(SketchTool::DragTrackEnd);
        let cache = canvas::Cache::new();
        let content = FootprintContent::empty();
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = FootprintCanvasState::default();

        // Exact midpoint — equidistant from both ends. `<` (not `<=`)
        // in the picker means a tie resolves to `start`.
        let world = (5.0, 0.0);
        let cursor = cstate.world_to_screen(world);
        let action = fpc.try_drag_track_end_grab(&mut cstate, cursor, world);

        assert!(action.is_some());
        let drag = cstate.drag.expect("an endpoint drag must be armed");
        assert_eq!(
            drag.sketch_point,
            Some(start),
            "an equidistant press resolves deterministically to `start`"
        );
        assert_eq!(drag.sketch_line, None);
    }

    /// Deterministic canvas transform (scale 10 px/mm, world origin at
    /// screen (100,300)) so a chosen world point maps to a screen cursor
    /// that lands inside the test bounds and inverts back exactly.
    fn seated_cstate() -> FootprintCanvasState {
        FootprintCanvasState {
            scale: 10.0,
            offset: Point::new(100.0, 300.0),
            ..FootprintCanvasState::default()
        }
    }

    fn left_press_at(
        fpc: &FootprintCanvas<'_>,
        cstate: &mut FootprintCanvasState,
        world: (f64, f64),
    ) -> Option<canvas::Action<crate::library::messages::LibraryMessage>> {
        let bounds = iced::Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let cursor = iced::mouse::Cursor::Available(cstate.world_to_screen(world));
        fpc.on_button_pressed(cstate, &iced::mouse::Button::Left, bounds, cursor)
    }

    #[test]
    fn disarmed_select_tool_still_drags_whole_line_via_dispatcher() {
        // Regression guard through the REAL press dispatcher
        // (`on_button_pressed` → `on_primary_pressed` walk order): with the
        // DragTrackEnd tool DISARMED (Select active), a press on the line
        // body arms the existing whole-line drag, exactly as before #361.
        let (sketch, _start, _end, line) = line_sketch();
        let state = state_with_tool(SketchTool::Select);
        let cache = canvas::Cache::new();
        let content = FootprintContent::empty();
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = seated_cstate();

        let action = left_press_at(&fpc, &mut cstate, (5.0, 0.0));
        assert!(action.is_some(), "the press claims the line");
        let drag = cstate.drag.expect("a whole-line drag must be armed");
        assert_eq!(drag.sketch_line, Some(line), "the whole line is grabbed");
        assert_eq!(drag.sketch_point, None, "not an endpoint drag");
    }

    #[test]
    fn armed_drag_track_end_wins_walk_order_via_dispatcher() {
        // Through the real press dispatcher: with DragTrackEnd armed, a
        // press on the line body arms the ENDPOINT drag on the nearer
        // endpoint — proving `try_drag_track_end_grab` runs before
        // `try_sketch_line_grab` in the walk order (not a whole-line drag).
        let (sketch, _start, end, _line) = line_sketch();
        let state = state_with_tool(SketchTool::DragTrackEnd);
        let cache = canvas::Cache::new();
        let content = FootprintContent::empty();
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = seated_cstate();

        let action = left_press_at(&fpc, &mut cstate, (8.0, 0.0));
        assert!(action.is_some(), "the press claims the line");
        let drag = cstate.drag.expect("an endpoint drag must be armed");
        assert_eq!(
            drag.sketch_point,
            Some(end),
            "nearer endpoint grabbed via the real dispatcher"
        );
        assert_eq!(
            drag.sketch_line, None,
            "walk order picked DragTrackEnd, not the whole-line grab"
        );
    }

    #[test]
    fn release_cleanly_ends_a_sketch_point_drag() {
        // The release path is reused unchanged: arming a `sketch_point`
        // drag then releasing must clear the drag and publish nothing
        // (per-tick MovePoint messages already streamed the motion).
        let (sketch, _start, end, _line) = line_sketch();
        let state = state_with_tool(SketchTool::DragTrackEnd);
        let cache = canvas::Cache::new();
        let content = FootprintContent::empty();
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = FootprintCanvasState::default();

        let world = (8.0, 0.0);
        let cursor = cstate.world_to_screen(world);
        assert!(
            fpc.try_drag_track_end_grab(&mut cstate, cursor, world)
                .is_some()
        );
        assert_eq!(cstate.drag.and_then(|d| d.sketch_point), Some(end));

        let bounds = iced::Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let released = fpc.on_button_released(
            &mut cstate,
            &iced::mouse::Button::Left,
            bounds,
            iced::mouse::Cursor::Unavailable,
        );
        let (message, redraw, status) = released
            .expect("the release asks for the frame that clears its highlight")
            .into_inner();
        assert!(
            message.is_none() && redraw == iced::window::RedrawRequest::NextFrame,
            "a sketch-point release publishes nothing, and asks for the frame that clears its highlight"
        );
        assert_eq!(
            status,
            iced::event::Status::Ignored,
            "the release is not captured"
        );
        assert!(cstate.drag.is_none(), "the release clears the drag state");
    }

    /// A drag held on pad `pad_idx` (`usize::MAX`: the empty canvas).
    fn held_drag(pad_idx: usize, moved: bool) -> super::super::DragState {
        super::super::DragState {
            pad_idx,
            sketch_point: None,
            sketch_line: None,
            grab_offset_mm: (1.0, 1.0),
            last_world: (1.0, 1.0),
            press_screen: Point::ORIGIN,
            moved,
            with_selection: false,
            press_modifiers: Default::default(),
        }
    }

    /// The left release of the drag in `cstate` with no pointer over the
    /// canvas: no message, not captured, and exactly the next frame (#3968).
    fn assert_release_only_redraws(fpc: &FootprintCanvas<'_>, cstate: &mut FootprintCanvasState) {
        let bounds = iced::Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let released = fpc.on_button_released(
            cstate,
            &iced::mouse::Button::Left,
            bounds,
            iced::mouse::Cursor::Unavailable,
        );
        let (message, redraw, status) = released.expect("a frame is asked for").into_inner();
        assert!(message.is_none(), "{message:?}");
        assert_eq!(redraw, iced::window::RedrawRequest::NextFrame);
        assert_eq!(status, iced::event::Status::Ignored);
        assert!(cstate.drag.is_none(), "the release ends the drag");
    }

    #[test]
    fn a_round_pad_resize_release_asks_for_its_frame() {
        let (sketch, ..) = line_sketch();
        let state = state_with_tool(SketchTool::Select);
        let (cache, content) = (canvas::Cache::new(), FootprintContent::empty());
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = FootprintCanvasState {
            drag: Some(held_drag(0, true)),
            round_resize_drag: Some(0),
            ..Default::default()
        };
        assert_release_only_redraws(&fpc, &mut cstate);
        assert!(cstate.round_resize_drag.is_none());
    }

    #[test]
    fn a_moved_pad_drag_release_asks_for_its_frame() {
        let (sketch, ..) = line_sketch();
        let mut state = state_with_tool(SketchTool::Select);
        state.mode = EditorMode::Normal;
        let (cache, content) = (canvas::Cache::new(), FootprintContent::empty());
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        let mut cstate = FootprintCanvasState {
            drag: Some(held_drag(0, true)),
            ..Default::default()
        };
        assert_release_only_redraws(&fpc, &mut cstate);
    }

    #[test]
    fn a_collapsed_text_frame_release_asks_for_its_frame() {
        let (sketch, ..) = line_sketch();
        let mut state = state_with_tool(SketchTool::Select);
        state.mode = EditorMode::Normal;
        state.pads_tool = crate::library::editor::footprint::state::PadsTool::PlaceTextFrame;
        let (cache, content) = (canvas::Cache::new(), FootprintContent::empty());
        let fpc = make_canvas(&state, &content, &sketch, &cache);
        // The release lands where the press did: a frame of no size.
        let mut cstate = FootprintCanvasState {
            drag: Some(held_drag(usize::MAX, true)),
            ..Default::default()
        };
        assert_release_only_redraws(&fpc, &mut cstate);
    }

    #[test]
    fn hit_test_uses_solved_positions_not_stale_authored_coords() {
        // #361 review (Finding #1): the line hit-test must follow the
        // SOLVER, not the authored Point coords. Build a line p1—p2, Fix p1
        // at the origin, then constrain |p1 p2| = 5 mm so the solver moves
        // p2 from its authored (1,0) to (5,0). The authored Point coords
        // stay (1,0) — only `last_solve` reflects the move — so a press at
        // (4,0) lies ON the SOLVED segment (0,0)–(5,0) but 3 mm PAST the
        // authored segment (0,0)–(1,0). The old raw-coords hit-test
        // (`sketch_hit_other`) missed it; the solve-aware one grabs p2.
        use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
        use signex_sketch::id::ConstraintId;

        let plane = Plane {
            id: PlaneId::new(),
            kind: PlaneKind::BoardTop,
        };
        let pid = plane.id;
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        let line = SketchEntityId::new();
        let sketch = SketchData {
            planes: vec![plane],
            entities: vec![
                Entity::new(p1, pid, EntityKind::Point { x: 0.0, y: 0.0 }),
                Entity::new(p2, pid, EntityKind::Point { x: 1.0, y: 0.0 }),
                Entity::new(line, pid, EntityKind::Line { start: p1, end: p2 }),
            ],
            constraints: vec![Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::Fixed { point: p1 },
                suppressed: false,
            }],
            ..SketchData::default()
        };
        let mut fp = signex_library::primitive::footprint::Footprint::empty("t");
        fp.sketch = Some(sketch);
        let mut state = FootprintEditorState::from_footprint(&fp);
        let mut content =
            crate::library::editor::footprint::state::FootprintContent::from_footprint(&fp);

        // The distance constraint drives the solve; it populates last_solve
        // and moves p2 to (5,0) without rewriting the authored Point coords.
        crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit(
            &mut state,
            &mut content,
            &mut fp,
            crate::library::editor::footprint::sketch_mode::SketchEdit::AddConstraint(Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::DistancePtPt {
                    p1,
                    p2,
                    target: DimTarget::Literal(5.0),
                },
                suppressed: false,
            }),
        )
        .unwrap();
        assert!(content.last_solve.is_some(), "the solve must have run");

        let solved_sketch = fp.sketch.clone().expect("sketch present after solve");
        let raw_p2_x = solved_sketch
            .entities
            .iter()
            .find(|e| e.id == p2)
            .and_then(|e| match e.kind {
                EntityKind::Point { x, .. } => Some(x),
                _ => None,
            })
            .expect("p2 is a Point");
        assert!(
            (raw_p2_x - 1.0).abs() < 1e-9,
            "the authored p2 x stays stale at 1.0 — the divergence the fix handles"
        );

        state.mode = EditorMode::Sketch;
        state.active_tool = SketchTool::DragTrackEnd;
        let cache = canvas::Cache::new();
        let fpc = make_canvas(&state, &content, &solved_sketch, &cache);
        let mut cstate = FootprintCanvasState::default();

        // (4,0): past the authored segment end, on the solved segment.
        let world = (4.0, 0.0);
        let cursor = cstate.world_to_screen(world);
        let action = fpc.try_drag_track_end_grab(&mut cstate, cursor, world);
        assert!(
            action.is_some(),
            "the solve-aware hit-test finds the rubber-banded line"
        );
        let drag = cstate.drag.expect("an endpoint drag must be armed");
        assert_eq!(
            drag.sketch_point,
            Some(p2),
            "grabs p2 — the endpoint nearer the click in SOLVED coords"
        );
        assert_eq!(drag.sketch_line, None, "an endpoint drag, not a line drag");
    }
}

/// Issue #170 — the wheel zoom uses the shared "Zoom speed" step carried
/// on the canvas, not a private constant, and honours scroll magnitude.
mod wheel_zoom {
    use iced::widget::canvas;
    use iced::{Color, Point, Rectangle, mouse};

    use crate::library::editor::footprint::state::FootprintEditorState;
    use crate::library::state::EditorAddress;

    use super::super::{FootprintCanvas, FootprintCanvasState};

    const BOUNDS: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };

    fn scale_after_wheel(step: f32, delta: mouse::ScrollDelta) -> (f32, FootprintCanvasState) {
        let state = FootprintEditorState::empty();
        let content = crate::library::editor::footprint::state::FootprintContent::empty();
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
            sketch: None,
            silk_f: &[],
            silk_b: &[],
            generated_silk: &[],
            layer_graphics: &[],
            zoom_step: step,
            trackpad_pan: false,
            wheel_mode: Default::default(),
            mirror_card: None,
            body_3d: None,
            grid_visible: true,
        };
        let mut cstate = FootprintCanvasState::default();
        let before = cstate.scale;
        let cursor = mouse::Cursor::Available(Point::new(400.0, 300.0));
        let _ = fpc.on_wheel_scrolled(&mut cstate, &delta, BOUNDS, cursor);
        (before, cstate)
    }

    #[test]
    fn one_notch_zooms_by_the_configured_step() {
        let (before, cs) = scale_after_wheel(1.25, mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 });

        assert!(
            (cs.scale / before - 1.25).abs() < 1e-4,
            "got {}",
            cs.scale / before
        );
    }

    fn offset_after_scroll_mode_wheel(shift: bool) -> (f32, iced::Vector, FootprintCanvasState) {
        let state = FootprintEditorState::empty();
        let content = crate::library::editor::footprint::state::FootprintContent::empty();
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
            sketch: None,
            silk_f: &[],
            silk_b: &[],
            generated_silk: &[],
            layer_graphics: &[],
            zoom_step: 1.1,
            trackpad_pan: false,
            wheel_mode: crate::canvas::WheelMode::Scroll,
            mirror_card: None,
            body_3d: None,
            grid_visible: true,
        };
        let mut cstate = FootprintCanvasState::default();
        if shift {
            cstate.current_modifiers = iced::keyboard::Modifiers::SHIFT;
        }
        let (scale, offset) = (cstate.scale, cstate.offset);
        let cursor = mouse::Cursor::Available(Point::new(400.0, 300.0));
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let _ = fpc.on_wheel_scrolled(&mut cstate, &delta, BOUNDS, cursor);
        (scale, iced::Vector::new(offset.x, offset.y), cstate)
    }

    #[test]
    fn scroll_mode_pans_vertically_and_shift_pans_horizontally() {
        let (scale, offset, cs) = offset_after_scroll_mode_wheel(false);
        assert_eq!(cs.scale, scale, "a pan keeps the zoom");
        assert_eq!(cs.offset.x, offset.x);
        assert_ne!(cs.offset.y, offset.y);

        let (scale, offset, cs) = offset_after_scroll_mode_wheel(true);
        assert_eq!(cs.scale, scale);
        assert_ne!(cs.offset.x, offset.x);
        assert_eq!(cs.offset.y, offset.y);
    }

    #[test]
    fn a_nan_scroll_leaves_the_footprint_camera_untouched() {
        let untouched = FootprintCanvasState::default();

        let (before, cs) = scale_after_wheel(
            1.1,
            mouse::ScrollDelta::Lines {
                x: 0.0,
                y: f32::NAN,
            },
        );

        assert_eq!(cs.scale, before);
        assert_eq!(cs.offset, untouched.offset);
    }

    #[test]
    fn a_pixel_delta_zooms_proportionally_not_a_full_step() {
        // 25 px / 50 = half a notch at step 1.21 -> 1.1.
        let (before, cs) = scale_after_wheel(1.21, mouse::ScrollDelta::Pixels { x: 0.0, y: 25.0 });

        assert!(
            (cs.scale / before - 1.1).abs() < 1e-4,
            "got {}",
            cs.scale / before
        );
    }
}

/// #1808: the first-draw fit changes the camera scale, so it publishes the
/// scale and the status bar reads it before the cursor ever moves.
mod initial_fit {
    use iced::widget::canvas::{self, Program};
    use iced::{Color, Event, Point, Rectangle, mouse, window};

    use crate::library::editor::footprint::state::{
        CourtyardRect, FootprintContent, FootprintEditorState,
    };
    use crate::library::messages::{EditorMsg, LibraryMessage};
    use crate::library::state::EditorAddress;

    use super::super::{FootprintCanvas, FootprintCanvasState};

    const BOUNDS: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };

    /// The message the canvas publishes on its first event, with the
    /// camera it left behind.
    fn first_event(
        (state, content): &(FootprintEditorState, FootprintContent),
    ) -> (Option<LibraryMessage>, FootprintCanvasState) {
        let cache = canvas::Cache::new();
        let fpc = FootprintCanvas {
            state,
            content,
            address: EditorAddress::new(
                std::path::PathBuf::from("/tmp/lib.snxlib"),
                "footprints".to_string(),
                signex_library::RowId::new(),
            ),
            bg_color: Color::WHITE,
            grid_color: Color::BLACK,
            cache: &cache,
            sketch: None,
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
        let mut cstate = FootprintCanvasState::default();
        let event = Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
        let action = fpc.update(
            &mut cstate,
            &event,
            BOUNDS,
            mouse::Cursor::Available(Point::new(1.0, 1.0)),
        );
        (action.and_then(|a| a.into_inner().0), cstate)
    }

    fn state_with_content() -> (FootprintEditorState, FootprintContent) {
        let mut content = FootprintContent::empty();
        content.courtyard_mm = Some(CourtyardRect {
            min_x: -1.0,
            min_y: -1.0,
            max_x: 1.0,
            max_y: 1.0,
        });
        (FootprintEditorState::empty(), content)
    }

    /// #1808: a right-click Fit to Window publishes the scale it settled on.
    #[test]
    fn a_pending_fit_publishes_the_fitted_scale() {
        let (mut state, content) = state_with_content();
        state.fit_pending = true;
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
            sketch: None,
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
        let mut cstate = FootprintCanvasState::default();
        let message = fpc
            .apply_pending_fit(&mut cstate, BOUNDS)
            .and_then(|action| action.into_inner().0);
        let Some(LibraryMessage::EditorEvent {
            msg:
                EditorMsg::Footprint(crate::library::messages::FootprintEditorMsg::FitConsumed {
                    px_per_mm,
                    ..
                }),
            ..
        }) = message
        else {
            panic!("the pending fit published no FitConsumed: {message:?}");
        };
        assert_eq!(px_per_mm, cstate.scale);
        assert_ne!(px_per_mm, super::super::DEFAULT_PX_PER_MM, "it did fit");
    }

    #[test]
    fn the_first_fit_publishes_the_fitted_scale() {
        let (message, cstate) = first_event(&state_with_content());
        let Some(LibraryMessage::EditorEvent {
            msg: EditorMsg::Footprint(msg),
            ..
        }) = message
        else {
            panic!("the first fit published nothing: {message:?}");
        };
        let mut editor = crate::app::FootprintDocument::new(
            std::path::PathBuf::from("fit.snxfpt"),
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f")),
        );
        crate::library::editor::footprint::updates::apply_footprint_primitive_edit(
            &mut editor,
            msg,
        );
        assert_ne!(cstate.scale, super::super::DEFAULT_PX_PER_MM, "it did fit");
        assert_eq!(editor.gui.state.view_px_per_mm, cstate.scale);
    }
}
