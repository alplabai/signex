//! A grip drop lands on the object as it is at the release (UX edge ruling,
//! docs/DECISIONS.md 2026-12-22), driven like `harness_grip_tests`: only what
//! the drag changed is written, so an edit made while the grip was held
//! stays; a drop whose object was deleted, or whose dragged coordinates
//! another edit changed, changes nothing, adds no undo step and says so in a
//! notice. Shapes and Bezier handles alike.

use iced::{Event, mouse};
use signex_i18n::{MessageId, Translatable, ids};
use signex_types::schematic::{
    FillType, Point, SchBezier, SchDrawing, SchematicSheet, SelectedItem, SelectedKind,
};

use super::drag_every_kind_tests::{app_with_sheet, deliver, moved_to};
use super::harness_grip_tests::assert_near;
use super::placement_tests::{doc, grid};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::{CanvasEvent, CanvasState, GripDrop};

const ID: uuid::Uuid = uuid::Uuid::from_u128(0x4143);

/// A snapping app showing `drawing`, selected.
fn app_with_selected(drawing: SchDrawing) -> Signex {
    let mut sheet = SchematicSheet::default();
    sheet.drawings.push(drawing);
    let mut app = app_with_sheet(sheet);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(ID, SelectedKind::Drawing)];
    app
}

fn placed(app: &Signex) -> Option<SchDrawing> {
    doc(app).drawings.iter().find(|d| d.uuid() == ID).cloned()
}

/// Where the active sheet's edit history stands.
fn steps(app: &Signex) -> usize {
    let engine = app.document_state.active_engine().expect("engine");
    engine.undo_position()
}

/// Press the grip at `from` and drag it to `to` in four steps, without
/// releasing; the canvas state that holds it.
fn hold(app: &mut Signex, from: Point, to: Point) -> CanvasState {
    let mut state = CanvasState::default();
    let hover = moved_to(app, from);
    let _ = deliver(app, &mut state, hover, from);
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let _ = deliver(app, &mut state, press, from);
    for step in 1..=4 {
        let f = f64::from(step) / 4.0;
        let at = Point::new(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        let moved = moved_to(app, at);
        let _ = deliver(app, &mut state, moved, at);
    }
    state
}

/// Release the grip `state` holds at `at`; the release's message, already
/// handed to `Signex::update`.
fn release(app: &mut Signex, state: &mut CanvasState, at: Point) -> Option<Message> {
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    deliver(app, state, release, at)
}

/// Another edit of the drawing while its grip is held: one undo step.
fn edit_meanwhile(app: &mut Signex, drawing: SchDrawing) {
    let command = signex_engine::Command::UpdateSchDrawing { drawing };
    assert!(app.apply_engine_command(command, true, true), "edited");
}

fn delete_meanwhile(app: &mut Signex) {
    let items = vec![SelectedItem::new(ID, SelectedKind::Drawing)];
    let command = signex_engine::Command::DeleteSelection { items };
    assert!(app.apply_engine_command(command, true, true), "deleted");
}

/// The release was cancelled: nothing changed since `before` (the drawing
/// and the history), and the newest notice says `why`.
fn assert_cancelled(app: &Signex, before: (Option<SchDrawing>, usize), why: MessageId) {
    assert_eq!(placed(app), before.0, "the drop changed nothing");
    assert_eq!(steps(app), before.1, "the drop added no undo step");
    let notice = app.ui_state.toasts.shown().last().map(|t| t.text.clone());
    assert_eq!(notice, Some(Translatable::from(why)), "the notice says why");
}

fn rect(start: Point, end: Point, width: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: ID,
        start,
        end,
        width,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

fn corners(drawing: Option<SchDrawing>) -> (Point, Point, f64) {
    match drawing {
        Some(SchDrawing::Rect {
            start, end, width, ..
        }) => (start, end, width),
        other => panic!("not a rectangle: {other:?}"),
    }
}

fn assert_shape_dropped(message: Option<Message>) {
    assert!(
        matches!(
            message,
            Some(Message::Edit(EditMsg::GripDropped(GripDrop::Drawing(_))))
        ),
        "the release drops the grip: {message:?}"
    );
}

/// The end corner is held while the stroke widens and the start corner
/// moves: the release keeps both and puts the end corner where it was
/// dragged, as one more undo step.
#[test]
fn an_edit_made_while_a_grip_is_held_stays() {
    let (start, end, to) = (grid(30.0, 30.0), grid(40.0, 36.0), grid(45.0, 38.0));
    let mut app = app_with_selected(rect(start, end, 0.0));
    let mut state = hold(&mut app, end, to);
    let moved_start = grid(28.0, 29.0);
    edit_meanwhile(&mut app, rect(moved_start, end, 0.5));
    let before = steps(&app);
    assert_shape_dropped(release(&mut app, &mut state, to));
    let (s, e, width) = corners(placed(&app));
    assert_eq!(width, 0.5, "the stroke stays");
    assert_near(s, moved_start, "the corner the grip does not move stays");
    assert_near(e, to, "the dragged corner lands");
    assert_eq!(steps(&app), before + 1, "one undo step");
}

#[test]
fn a_drop_whose_corner_was_moved_meanwhile_is_cancelled() {
    let (start, end, to) = (grid(30.0, 30.0), grid(40.0, 36.0), grid(45.0, 38.0));
    let mut app = app_with_selected(rect(start, end, 0.0));
    let mut state = hold(&mut app, end, to);
    edit_meanwhile(&mut app, rect(start, grid(41.0, 37.0), 0.0));
    let before = (placed(&app), steps(&app));
    let _ = release(&mut app, &mut state, to);
    assert_cancelled(&app, before, ids::OVERLAY_GRIP_DROP_CHANGED);
}

#[test]
fn a_drop_whose_shape_was_deleted_meanwhile_is_cancelled() {
    let (start, end, to) = (grid(30.0, 30.0), grid(40.0, 36.0), grid(45.0, 38.0));
    let mut app = app_with_selected(rect(start, end, 0.0));
    let mut state = hold(&mut app, end, to);
    delete_meanwhile(&mut app);
    let before = (placed(&app), steps(&app));
    assert_eq!(before.0, None, "deleted");
    let _ = release(&mut app, &mut state, to);
    assert_cancelled(&app, before, ids::OVERLAY_GRIP_DROP_GONE);
}

fn curve(c1: Point, end: Point, width: f64) -> SchDrawing {
    SchDrawing::Bezier(SchBezier {
        uuid: ID,
        start: grid(30.0, 30.0),
        c1,
        c2: grid(50.0, 46.0),
        end,
        width,
        stroke_color: None,
        line_style: Default::default(),
        ends: Default::default(),
        locked: false,
    })
}

fn bezier_points(drawing: Option<SchDrawing>) -> ([Point; 4], f64) {
    match drawing {
        Some(SchDrawing::Bezier(curve)) => (curve.points(), curve.width),
        other => panic!("not a Bezier: {other:?}"),
    }
}

/// C1 is held while the stroke widens and the end point moves: the release
/// writes C1 alone, over the curve as it is then.
#[test]
fn a_bezier_drop_writes_only_the_moved_point() {
    let (c1, end, to) = (grid(30.0, 46.0), grid(50.0, 30.0), grid(34.0, 50.0));
    let mut app = app_with_selected(curve(c1, end, 0.0));
    let mut state = hold(&mut app, c1, to);
    let moved_end = grid(52.0, 31.0);
    edit_meanwhile(&mut app, curve(c1, moved_end, 0.5));
    let before = steps(&app);
    let released = release(&mut app, &mut state, to);
    assert!(
        matches!(
            released,
            Some(Message::CanvasEvent(
                CanvasEvent::BezierPointsDragged { .. }
            ))
        ),
        "the release drops the handle: {released:?}"
    );
    let (points, width) = bezier_points(placed(&app));
    assert_eq!(width, 0.5, "the stroke stays");
    assert_near(points[1], to, "C1 lands");
    assert_near(points[3], moved_end, "the end moved meanwhile stays");
    assert_eq!(steps(&app), before + 1, "one undo step");
}

#[test]
fn a_bezier_drop_whose_point_moved_meanwhile_is_cancelled() {
    let (c1, end, to) = (grid(30.0, 46.0), grid(50.0, 30.0), grid(34.0, 50.0));
    let mut app = app_with_selected(curve(c1, end, 0.0));
    let mut state = hold(&mut app, c1, to);
    edit_meanwhile(&mut app, curve(grid(31.0, 47.0), end, 0.0));
    let before = (placed(&app), steps(&app));
    let _ = release(&mut app, &mut state, to);
    assert_cancelled(&app, before, ids::OVERLAY_GRIP_DROP_CHANGED);
}

#[test]
fn a_bezier_drop_whose_curve_was_deleted_meanwhile_is_cancelled() {
    let (c1, end, to) = (grid(30.0, 46.0), grid(50.0, 30.0), grid(34.0, 50.0));
    let mut app = app_with_selected(curve(c1, end, 0.0));
    let mut state = hold(&mut app, c1, to);
    delete_meanwhile(&mut app);
    let before = (placed(&app), steps(&app));
    let _ = release(&mut app, &mut state, to);
    assert_cancelled(&app, before, ids::OVERLAY_GRIP_DROP_GONE);
}
