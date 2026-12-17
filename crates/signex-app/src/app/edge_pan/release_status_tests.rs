//! #3997 — the board's gesture releases reach the edge pan's link and are
//! left uncaptured, so the pointer listener sends no second update for
//! them, as for the sheet (#3976). The symbol editor's are pinned in its
//! canvas's `release_status_tests`.

use std::path::PathBuf;

use iced::event::Status;
use iced::widget::canvas::Program as _;
use iced::{Event, Point, Rectangle, mouse};

use super::tests::{SIZE, bare_app};
use super::window_input::WindowInput;
use crate::app::{Message, Signex};
use crate::pcb_canvas::{PcbCanvas, PcbCanvasState};

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: SIZE.width,
    height: SIZE.height,
};
const MIDDLE: Point = Point::new(400.0, 300.0);

fn moved_to(at: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position: at })
}

fn left_press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
}

fn left_release() -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
}

/// An empty board tab, active, with no tool armed, and the main window.
fn board_app() -> (Signex, iced::window::Id) {
    let mut app = bare_app();
    let board = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "footprints": []
    }))
    .expect("an empty board");
    app.open_pcb_tab(PathBuf::from("edge.snxpcb"), "edge".into(), board);
    assert!(app.interaction_state.pcb_tool.is_none(), "precondition");
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    (app, main)
}

/// Whether the listener would send a second update for a left release the
/// canvas left with `status` in the main window.
fn passed_on(status: Status, main: iced::window::Id) -> bool {
    WindowInput::LeftButtonReleased.is_passed_on(status, main, Some(main))
}

/// Send `event` to the board canvas; the message it published and the
/// status it left the event with.
fn send_board(
    app: &Signex,
    state: &mut PcbCanvasState,
    event: Event,
    at: Point,
) -> (Option<Message>, Status) {
    let canvas: &PcbCanvas = &app.interaction_state.pcb_canvas;
    let cursor = mouse::Cursor::Available(at);
    canvas
        .update(state, &event, BOUNDS, cursor)
        .map_or((None, Status::Ignored), |action| {
            let (message, _, status) = action.into_inner();
            (message, status)
        })
}

/// A board press at `MIDDLE`, then the pointer at each of `path`; the
/// release at the last point, as the board canvas leaves it.
fn board_gesture(app: &Signex, path: &[Point], cancel: bool) -> (Option<Message>, Status) {
    let mut state = PcbCanvasState::default();
    send_board(app, &mut state, moved_to(MIDDLE), MIDDLE);
    send_board(app, &mut state, left_press(), MIDDLE);
    let mut at = MIDDLE;
    for &point in path {
        send_board(app, &mut state, moved_to(point), point);
        at = point;
    }
    if cancel {
        // Esc drops the box before the release.
        app.interaction_state.pcb_canvas.cancel_marquee();
    }
    send_board(app, &mut state, left_release(), at)
}

#[test]
fn a_board_click_release_ends_the_drag_with_no_listener_message() {
    let (app, main) = board_app();
    let (message, status) = board_gesture(&app, &[], false);
    assert!(
        matches!(message, Some(Message::PcbCanvas(_))),
        "precondition: the click is published: {message:?}"
    );
    assert!(!passed_on(status, main), "no second update for the release");
    let link = &app.interaction_state.pcb_canvas.edge_pan;
    assert!(!link.drag_held(true), "the link saw the release");
}

#[test]
fn a_board_marquee_release_ends_the_drag_with_no_listener_message() {
    let (app, main) = board_app();
    let path = [Point::new(450.0, 330.0), Point::new(500.0, 360.0)];
    let (message, status) = board_gesture(&app, &path, false);
    assert!(
        matches!(message, Some(Message::PcbCanvas(_))),
        "precondition: the box is published: {message:?}"
    );
    assert!(!passed_on(status, main), "no second update for the release");
    let link = &app.interaction_state.pcb_canvas.edge_pan;
    assert!(!link.drag_held(true), "the link saw the release");
}

#[test]
fn a_cancelled_board_marquee_release_sends_nothing_and_no_listener_message() {
    let (app, main) = board_app();
    let path = [Point::new(450.0, 330.0), Point::new(500.0, 360.0)];
    let (message, status) = board_gesture(&app, &path, true);
    assert!(message.is_none(), "a cancelled box selects nothing");
    assert!(!passed_on(status, main), "no second update for the release");
}
