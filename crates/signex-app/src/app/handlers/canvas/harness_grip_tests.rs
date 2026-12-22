//! The resize grips of a selected harness connector (#4142), driven like
//! `drag_every_kind_tests`: the real canvas program turns the pointer events
//! into messages and `Signex::update` handles them. The tip-end grip sets the
//! width on the grid, at least one grid step; the flat-end grip moves the
//! flat side with the tip end fixed; a drop is one undo step.

use iced::{Event, mouse};
use signex_types::schematic::{
    GRID_MM, HarnessConnector, HarnessEntry, Point, SchematicSheet, SelectedItem, SelectedKind,
};

use super::drag_every_kind_tests::{app_with_sheet, deliver, grab_point, moved_to};
use super::placement_tests::{doc, grid};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::{CanvasState, GripDrop};

fn connector(rotation: f64) -> HarnessConnector {
    HarnessConnector {
        uuid: uuid::Uuid::from_u128(1),
        harness_type: "SPI_BUS".into(),
        position: grid(40.0, 40.0),
        width: grid(8.0, 0.0).x,
        entry_pitch: 2.54,
        rotation,
        entries: vec![HarnessEntry {
            uuid: uuid::Uuid::from_u128(2),
            name: "SCK".into(),
        }],
        locked: false,
    }
}

/// A snapping app showing `c`, selected by a press and release on its body.
fn app_with_selected(c: &HarnessConnector) -> Signex {
    let mut sheet = SchematicSheet::default();
    sheet.harness.connectors.push(c.clone());
    let mut app = app_with_sheet(sheet);
    let item = SelectedItem::new(c.uuid, SelectedKind::HarnessConnector);
    let body = c.position;
    let near = Point::new(body.x + c.width / 2.0, body.y + 0.5);
    let at = grab_point(&app, item, near);
    let mut state = CanvasState::default();
    let left = mouse::Button::Left;
    let hover = moved_to(&app, at);
    let _ = deliver(&mut app, &mut state, hover, at);
    let _ = deliver(&mut app, &mut state, press(left), at);
    let _ = deliver(&mut app, &mut state, release(left), at);
    let selected = &app.interaction_state.active_canvas().selected;
    assert_eq!(selected, &vec![item], "the connector is selected");
    app
}

fn press(button: mouse::Button) -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(button))
}

fn release(button: mouse::Button) -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(button))
}

/// Press at `from`, drag to `to` in four steps, release; the release's
/// message, already handed to `Signex::update`.
pub(super) fn drag(app: &mut Signex, from: Point, to: Point) -> Option<Message> {
    let mut state = CanvasState::default();
    let left = mouse::Button::Left;
    let hover = moved_to(app, from);
    let _ = deliver(app, &mut state, hover, from);
    let _ = deliver(app, &mut state, press(left), from);
    for step in 1..=4 {
        let f = f64::from(step) / 4.0;
        let at = Point::new(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        let moved = moved_to(app, at);
        let _ = deliver(app, &mut state, moved, at);
    }
    deliver(app, &mut state, release(left), to)
}

fn placed(app: &Signex) -> HarnessConnector {
    doc(app).harness.connectors[0].clone()
}

pub(super) fn assert_near(a: Point, b: Point, what: &str) {
    assert!(
        (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6,
        "{what}: {a:?} against {b:?}"
    );
}

fn assert_dropped(message: Option<Message>) {
    assert!(
        matches!(
            message,
            Some(Message::Edit(EditMsg::GripDropped(
                GripDrop::HarnessConnector(_)
            )))
        ),
        "the release drops the grip: {message:?}"
    );
}

#[test]
fn a_press_on_a_grip_takes_that_end() {
    let c = connector(0.0);
    let mut app = app_with_selected(&c);
    assert_dropped(drag(&mut app, c.tip_point(), grid(55.0, 42.0)));
    let after = placed(&app);
    assert_near(after.flat_point(), c.flat_point(), "tip grip: flat stays");
    assert_near(after.tip_point(), grid(55.0, 42.0), "tip follows");

    let mut app = app_with_selected(&c);
    assert_dropped(drag(&mut app, c.flat_point(), grid(35.0, 42.0)));
    let after = placed(&app);
    assert_near(after.tip_point(), c.tip_point(), "flat grip: tip stays");
    assert_near(after.flat_point(), grid(35.0, 42.0), "flat follows");
}

#[test]
fn a_tip_drag_commits_the_snapped_width_and_one_undo_restores_the_connector() {
    let c = connector(0.0);
    let mut app = app_with_selected(&c);
    // Off the grid: the width still lands on it.
    let to = Point::new(grid(55.0, 0.0).x + 0.3, grid(0.0, 42.0).y);
    assert_dropped(drag(&mut app, c.tip_point(), to));
    let after = placed(&app);
    assert!(
        (after.width - grid(13.0, 0.0).x).abs() < 1e-6,
        "13 grid steps: {}",
        after.width
    );
    assert_near(after.position, c.position, "the corner stays");

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(placed(&app), c, "one undo puts the connector back");
}

/// A press beside the grip's centre with a pointer that shakes by a pixel is
/// a click: the end does not jump to the cursor's grid point.
#[test]
fn a_click_on_a_grip_resizes_nothing() {
    let mut c = connector(0.0);
    // The tip off the grid, so a drag to any grid point would change it.
    c.width += 0.4 * GRID_MM;
    let mut app = app_with_selected(&c);
    let px = 1.0 / f64::from(app.interaction_state.active_canvas().live_camera().2);
    let from = Point::new(c.tip_point().x + 3.0 * px, c.tip_point().y);
    let shaken = Point::new(from.x + px, from.y + px);
    let left = mouse::Button::Left;
    let mut state = CanvasState::default();
    let hover = moved_to(&app, from);
    let _ = deliver(&mut app, &mut state, hover, from);
    let _ = deliver(&mut app, &mut state, press(left), from);
    let shake = moved_to(&app, shaken);
    let _ = deliver(&mut app, &mut state, shake, shaken);
    let released = deliver(&mut app, &mut state, release(left), shaken);
    assert!(released.is_none(), "nothing is dropped: {released:?}");
    assert_eq!(placed(&app), c, "the connector is as it was");

    // The control: the same press dragged further takes the end along.
    assert_dropped(drag(&mut app, from, grid(55.0, 42.0)));
    assert_near(placed(&app).tip_point(), grid(55.0, 42.0), "tip follows");
}

#[test]
fn a_tip_left_connector_resizes_from_its_left_end() {
    let c = connector(180.0);
    assert_near(c.tip_point(), grid(38.0, 42.0), "the tip is on the left");
    let mut app = app_with_selected(&c);
    assert_dropped(drag(&mut app, c.tip_point(), grid(33.0, 42.0)));
    let after = placed(&app);
    assert!(
        (after.width - grid(13.0, 0.0).x).abs() < 1e-6,
        "13 grid steps: {}",
        after.width
    );
    assert_near(after.flat_point(), c.flat_point(), "the flat side stays");
    assert_near(after.position, grid(35.0, 40.0), "grows left");
    assert_eq!(after.rotation, 180.0);
}

#[test]
fn the_width_never_goes_below_one_grid_step() {
    let c = connector(0.0);
    let mut app = app_with_selected(&c);
    // Past the flat side.
    assert_dropped(drag(&mut app, c.tip_point(), grid(30.0, 42.0)));
    let after = placed(&app);
    assert!(
        (after.width - GRID_MM).abs() < 1e-9,
        "one grid step: {}",
        after.width
    );
    assert_near(after.flat_point(), c.flat_point(), "the flat side stays");
}
