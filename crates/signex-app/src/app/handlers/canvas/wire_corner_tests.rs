//! #2372: flipping the corner and stepping the corner mode while a wire is
//! drawn, through the catalog commands and `Signex::update`.

use iced::{Point as P, Rectangle, Size};
use signex_i18n::{ids, t};
use signex_types::corner::CornerMode;
use signex_types::schematic::Point;

use super::super::super::*;
use super::placement_tests::{app_with_tool, click, grid};
use crate::app::command::CommandArgs;
use crate::app::command::bridge::core_to_message;
use crate::keymap::AppCommandId;

/// Run the catalog command `id` the way a key bound to it does.
fn run(app: &mut Signex, id: &str) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let message = core_to_message(&command, &CommandArgs::none()).expect("bridged");
    let _ = app.update(message);
}

fn flip(app: &mut Signex) {
    run(app, "switch_segment_posture");
}

fn cycle(app: &mut Signex) {
    run(app, "cycle_wire_bus_graphic_mode");
}

fn at(p: Point) -> (f64, f64) {
    (p.x, p.y)
}

/// The rubber-band legs the canvas draws towards `cursor`, in screen space.
fn rubber(app: &Signex, cursor: Point) -> Vec<(P, P)> {
    let window = iced::window::Id::unique();
    let canvas = crate::canvas::SchematicCanvas::new(
        app.interaction_state.active_canvas(),
        app.canvas_view_prefs(window),
    );
    let bounds = Rectangle::new(P::ORIGIN, Size::new(2000.0, 2000.0));
    canvas
        .wire_preview_strokes(bounds, P::ORIGIN, Some(cursor))
        .expect("a wire is in progress")
        .rubber
        .into_iter()
        .map(|(a, b, _)| (a, b))
        .collect()
}

fn is_horizontal((a, b): (P, P)) -> bool {
    a.y == b.y && a.x != b.x
}

fn is_vertical((a, b): (P, P)) -> bool {
    a.x == b.x && a.y != b.y
}

fn wire_ends(app: &Signex) -> Vec<(Point, Point)> {
    let engine = app.document_state.active_engine().expect("engine");
    engine
        .document()
        .wires
        .iter()
        .map(|w| (w.start, w.end))
        .collect()
}

fn has_wire(app: &Signex, a: Point, b: Point) -> bool {
    let near = |p: Point, q: Point| (p.x - q.x).abs() < 1e-6 && (p.y - q.y).abs() < 1e-6;
    wire_ends(app)
        .iter()
        .any(|&(s, e)| (near(s, a) && near(e, b)) || (near(s, b) && near(e, a)))
}

#[test]
fn the_flip_turns_the_preview_corner_and_adds_no_undo_step() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(grid(0.0, 0.0)));
    let cursor = grid(10.0, 6.0);

    let legs = rubber(&app, cursor);
    assert_eq!(legs.len(), 2);
    assert!(is_horizontal(legs[0]) && is_vertical(legs[1]), "{legs:?}");

    flip(&mut app);
    let legs = rubber(&app, cursor);
    assert_eq!(legs.len(), 2);
    assert!(is_vertical(legs[0]) && is_horizontal(legs[1]), "{legs:?}");

    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "a flip is not an edit");
    assert!(wire_ends(&app).is_empty());
    assert!(app.interaction_state.wire_drawing, "the run is still open");

    flip(&mut app);
    let legs = rubber(&app, cursor);
    assert!(is_horizontal(legs[0]), "a second flip turns it back");
}

#[test]
fn the_mode_steps_through_90_45_start_45_end_and_any_angle() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(grid(0.0, 0.0)));
    let mut seen = Vec::new();
    for _ in 0..4 {
        cycle(&mut app);
        seen.push(app.interaction_state.corner_rule.mode);
    }
    assert_eq!(
        seen,
        [
            CornerMode::Angle45Start,
            CornerMode::Angle45End,
            CornerMode::FreeAngle,
            CornerMode::Ortho90,
        ]
    );
    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "a mode change is not an edit");

    // 45 degrees start: the diagonal leads, the horizontal leg follows.
    cycle(&mut app);
    let legs = rubber(&app, grid(10.0, 6.0));
    assert_eq!(legs.len(), 2);
    assert!(!is_horizontal(legs[0]) && !is_vertical(legs[0]), "{legs:?}");
    assert!(is_horizontal(legs[1]), "{legs:?}");
    // Any angle: one straight leg to the cursor.
    cycle(&mut app);
    cycle(&mut app);
    assert_eq!(rubber(&app, grid(10.0, 6.0)).len(), 1);
}

#[test]
fn the_status_bar_names_the_corner_while_the_wire_tool_is_active() {
    let mut app = app_with_tool(Tool::Wire);
    let window = iced::window::Id::unique();
    let i18n = app.ui_state.i18n.clone();
    let note = |id| {
        Some(crate::status_bar::Activity::note(
            t!(i18n, id).into_string(),
        ))
    };

    assert_eq!(
        app.status_activity(window),
        note(ids::EDITORS_WIRE_CORNER_HORIZONTAL_FIRST)
    );
    flip(&mut app);
    assert_eq!(
        app.status_activity(window),
        note(ids::EDITORS_WIRE_CORNER_VERTICAL_FIRST)
    );
    cycle(&mut app);
    // 45 degrees start, flipped: the diagonal comes last.
    assert_eq!(
        app.status_activity(window),
        note(ids::EDITORS_WIRE_CORNER_DIAGONAL_LAST)
    );
    cycle(&mut app);
    assert_eq!(
        app.status_activity(window),
        note(ids::EDITORS_WIRE_CORNER_DIAGONAL_FIRST)
    );
    cycle(&mut app);
    assert_eq!(
        app.status_activity(window),
        note(ids::EDITORS_WIRE_CORNER_ANY_ANGLE)
    );

    app.interaction_state.current_tool = Tool::Select;
    assert_eq!(
        app.status_activity(window),
        None,
        "only while drawing wires"
    );
}

#[test]
fn committed_wires_follow_the_chosen_corner_and_the_flip_persists() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(grid(0.0, 0.0)));
    flip(&mut app);
    click(&mut app, at(grid(10.0, 6.0)));
    assert!(
        has_wire(&app, grid(0.0, 0.0), grid(0.0, 6.0))
            && has_wire(&app, grid(0.0, 6.0), grid(10.0, 6.0)),
        "vertical first: {:?}",
        wire_ends(&app)
    );

    // The second click ended that wire (docs/DECISIONS.md, 2026-11-24, Caner:
    // the wire tool no longer continues a wire), so the next wire starts with
    // its own first click and keeps the flip.
    assert!(!app.interaction_state.wire_drawing);
    click(&mut app, at(grid(10.0, 6.0)));
    click(&mut app, at(grid(14.0, 10.0)));
    assert!(
        has_wire(&app, grid(10.0, 6.0), grid(10.0, 10.0))
            && has_wire(&app, grid(10.0, 10.0), grid(14.0, 10.0)),
        "still vertical first: {:?}",
        wire_ends(&app)
    );
    assert!(app.interaction_state.corner_rule.is_flipped);
}

/// Press `Space` in the main window through the real key path, so the
/// active (default) keymap profile resolves it.
fn press_space(app: &mut Signex, modifiers: iced::keyboard::Modifiers) {
    use iced::keyboard;
    let window = app.ui_state.main_window_id.expect("main window");
    let key = keyboard::Key::Named(keyboard::key::Named::Space);
    let event = keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Space),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    };
    let _ = app.handle_key_input(window, event);
}

#[test]
fn space_mid_wire_in_the_default_profile_bends_the_run_without_an_undo_step() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(grid(0.0, 0.0)));

    press_space(&mut app, iced::keyboard::Modifiers::default());
    assert!(app.interaction_state.corner_rule.is_flipped, "Space flips");
    let legs = rubber(&app, grid(10.0, 6.0));
    assert!(is_vertical(legs[0]), "{legs:?}");

    press_space(&mut app, iced::keyboard::Modifiers::SHIFT);
    assert_eq!(
        app.interaction_state.corner_rule.mode,
        CornerMode::Angle45Start,
        "Shift+Space steps the mode"
    );

    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "bending the run is not an edit");
    assert!(app.interaction_state.wire_drawing, "the run is still open");
}

#[test]
fn space_with_a_selection_and_no_run_still_rotates() {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let mut app = app_with_tool(Tool::Wire);
    let rule = app.interaction_state.corner_rule;
    let (_, placed) = app.place_wire_at(grid(0.0, 0.0), grid(10.0, 0.0), rule);
    assert!(placed);
    let wire = app
        .document_state
        .active_engine()
        .expect("engine")
        .document()
        .wires[0]
        .uuid;
    app.interaction_state.current_tool = Tool::Select;
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(wire, SelectedKind::Wire)];
    let before = wire_ends(&app);

    press_space(&mut app, iced::keyboard::Modifiers::default());
    let after = wire_ends(&app);
    assert_eq!(after.len(), 1);
    assert!(
        (after[0].0.x - after[0].1.x).abs() < 1e-6,
        "the horizontal wire turned vertical: {before:?} -> {after:?}"
    );
    assert_eq!(
        app.interaction_state.corner_rule, rule,
        "no run, so the corner is left alone"
    );
}

#[test]
fn a_45_degree_commit_matches_its_preview() {
    let mut app = app_with_tool(Tool::Bus);
    click(&mut app, at(grid(0.0, 0.0)));
    cycle(&mut app);
    cycle(&mut app);
    assert_eq!(
        app.interaction_state.corner_rule.mode,
        CornerMode::Angle45End
    );
    click(&mut app, at(grid(10.0, 4.0)));
    let buses: Vec<(Point, Point)> = app
        .document_state
        .active_engine()
        .expect("engine")
        .document()
        .buses
        .iter()
        .map(|b| (b.start, b.end))
        .collect();
    let near = |p: Point, q: Point| (p.x - q.x).abs() < 1e-6 && (p.y - q.y).abs() < 1e-6;
    let corner = grid(6.0, 0.0);
    assert_eq!(buses.len(), 2, "{buses:?}");
    assert!(near(buses[0].0, grid(0.0, 0.0)) && near(buses[0].1, corner));
    assert!(near(buses[1].0, corner) && near(buses[1].1, grid(10.0, 4.0)));
}

/// The routing preview of a bus and of a wire strokes each leg as a placed
/// segment does: round ends, so the bend closes, at the placed width.
#[test]
fn the_routing_preview_joins_its_corners_like_a_placed_segment() {
    for tool in [Tool::Bus, Tool::Wire] {
        let mut app = app_with_tool(tool);
        click(&mut app, at(grid(0.0, 0.0)));
        let window = iced::window::Id::unique();
        let canvas = crate::canvas::SchematicCanvas::new(
            app.interaction_state.active_canvas(),
            app.canvas_view_prefs(window),
        );
        let bounds = Rectangle::new(P::ORIGIN, Size::new(2000.0, 2000.0));
        let colour = iced::Color::BLACK;
        let preview = canvas
            .wire_preview_strokes(bounds, P::ORIGIN, Some(grid(10.0, 6.0)))
            .expect("a route is in progress");
        let widths: Vec<f32> = preview.rubber.iter().map(|l| l.2).collect();
        let strokes = preview.styled(colour);
        assert_eq!(strokes.len(), 2, "{tool:?}: one leg each side of the bend");
        for ((_, _, stroke), width) in strokes.iter().zip(widths) {
            let placed = crate::renderer_scene_canvas::solid_line_stroke(width, colour);
            assert_eq!(stroke.width, placed.width, "{tool:?}");
            assert_eq!(
                format!("{:?} {:?}", stroke.line_cap, stroke.line_join),
                format!("{:?} {:?}", placed.line_cap, placed.line_join),
                "{tool:?}"
            );
            assert!(matches!(
                stroke.line_cap,
                iced::widget::canvas::LineCap::Round
            ));
        }
    }
}

/// #2632: the 90° / 45° / Any pill takes the one corner path a key takes:
/// the flip is kept and the preview is drawn again at once.
#[test]
fn the_corner_pill_mid_wire_redraws_the_preview() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, at(grid(0.0, 0.0)));
    flip(&mut app);
    let before = app.interaction_state.active_canvas().overlay_cache_clears;
    let picked = crate::active_bar::ActiveBarMsg::CornerModePicked(CornerMode::Angle45Start);
    let _ = app.update(Message::ActiveBar(picked));
    let rule = app.interaction_state.corner_rule;
    assert_eq!(rule.mode, CornerMode::Angle45Start);
    assert!(rule.is_flipped, "the flip is kept");
    let after = app.interaction_state.active_canvas().overlay_cache_clears;
    assert!(after > before, "the preview is drawn again at once");
    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "a mode change is not an edit");
}
