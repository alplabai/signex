//! A click on a Bezier handle, an image handle or a timing diagram's scale
//! grip, with the pointer shaking by a pixel or two, changes nothing and adds
//! no undo step, as a click on a resize grip does (`harness_grip_tests`).
//! All of them share one press point (`grips::left_the_press`). Snapping is
//! off, so any follow at all would change the object.

use iced::{Event, mouse};
use signex_types::schematic::{
    Point, SchBezier, SchDrawing, SchImage, SchTimingDiagram, SchematicSheet, SelectedItem,
    SelectedKind,
};

use super::drag_every_kind_tests::{app_with_sheet, deliver, moved_to};
use super::placement_tests::doc;
use crate::app::{Message, Signex};
use crate::canvas::CanvasState;

const ID: uuid::Uuid = uuid::Uuid::from_u128(0x4142);

/// An app showing `drawing`, selected, with snapping off.
fn app_with_selected(drawing: SchDrawing) -> Signex {
    let mut sheet = SchematicSheet::default();
    sheet.drawings.push(drawing);
    let mut app = app_with_sheet(sheet);
    app.ui_state.snap_enabled = false;
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(ID, SelectedKind::Drawing)];
    app
}

/// Where the active sheet's edit history stands.
fn steps(app: &Signex) -> usize {
    let engine = app.document_state.active_engine().expect("engine");
    engine.undo_position()
}

/// Press at `at`, move `px` screen pixels right and as many down, release;
/// the release's message, already handed to `Signex::update`.
fn shaken_click(app: &mut Signex, at: Point, px: f64) -> Option<Message> {
    let mm = px / f64::from(app.interaction_state.active_canvas().live_camera().2);
    let shaken = Point::new(at.x + mm, at.y + mm);
    let left = mouse::Button::Left;
    let mut state = CanvasState::default();
    let hover = moved_to(app, at);
    let _ = deliver(app, &mut state, hover, at);
    let press = Event::Mouse(mouse::Event::ButtonPressed(left));
    let _ = deliver(app, &mut state, press, at);
    let shake = moved_to(app, shaken);
    let _ = deliver(app, &mut state, shake, shaken);
    let release = Event::Mouse(mouse::Event::ButtonReleased(left));
    deliver(app, &mut state, release, shaken)
}

/// A press on the grip at `at`, shaken by one and by two pixels each way
/// (under 3 px from the press), then released: nothing is sent, the drawing
/// is as it was and the history did not move.
fn assert_a_shaken_click_changes_nothing(drawing: SchDrawing, at: Point) {
    for px in [1.0, 2.0] {
        let mut app = app_with_selected(drawing.clone());
        let before = doc(&app).drawings.clone();
        let step = steps(&app);
        let released = shaken_click(&mut app, at, px);
        assert!(released.is_none(), "{px} px: nothing dropped: {released:?}");
        assert_eq!(doc(&app).drawings, before, "{px} px: as it was");
        assert_eq!(steps(&app), step, "{px} px: no undo step");
    }
}

#[test]
fn a_shaken_click_on_a_bezier_handle_changes_nothing() {
    let curve = SchBezier {
        uuid: ID,
        start: Point::new(30.0, 30.0),
        c1: Point::new(30.0, 50.0),
        c2: Point::new(60.0, 50.0),
        end: Point::new(60.0, 30.0),
        width: 0.0,
        stroke_color: None,
        line_style: Default::default(),
        ends: Default::default(),
        locked: false,
    };
    assert_a_shaken_click_changes_nothing(SchDrawing::Bezier(curve), Point::new(30.0, 50.0));
}

#[test]
fn a_shaken_click_on_an_image_handle_changes_nothing() {
    let image = SchImage::new(
        ID,
        Point::new(40.0, 40.0),
        (20.0, 10.0),
        "assets/images/plot.png".into(),
        String::new(),
    );
    // The bottom-right corner handle.
    assert_a_shaken_click_changes_nothing(SchDrawing::Image(image), Point::new(60.0, 50.0));
}

#[test]
fn a_shaken_click_on_a_timing_grip_changes_nothing() {
    let diagram = SchTimingDiagram::new(ID, Point::new(40.0, 40.0), String::new(), [10.0, 5.0]);
    // No drawing has landed, so the box is the placeholder of `size_mm`.
    let placement = signex_output::timing::TimingPlacement::of(&diagram, (10.0, 5.0));
    let (lo, corner) = placement.bounds();
    let at = Point::new(corner[0], corner[1]);
    // The scale rounds to whole percent, so the test holds only if a 1 px
    // shake would change it were the grip to follow: the reach along the
    // box's diagonal that 1 px on each axis adds (as `scale_at` reads it)
    // must be at least 1 % (4 % at the default zoom).
    let app = app_with_selected(SchDrawing::TimingDiagram(diagram.clone()));
    let px_mm = 1.0 / f64::from(app.interaction_state.active_canvas().live_camera().2);
    let (w, h) = (corner[0] - lo[0], corner[1] - lo[1]);
    let percent_per_px = 100.0 * px_mm * (w + h) / (w * w + h * h);
    assert!(percent_per_px >= 1.0, "1 px is {percent_per_px} %");
    assert_a_shaken_click_changes_nothing(SchDrawing::TimingDiagram(diagram), at);
}
