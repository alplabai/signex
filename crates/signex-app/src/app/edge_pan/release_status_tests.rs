//! #3997 — the board's gesture releases reach the edge pan's link and are
//! left uncaptured, so the pointer listener sends no second update for
//! them, as for the sheet (#3976). The symbol editor's are pinned in its
//! canvas's `release_status_tests`.

use iced::Point;
use iced::event::Status;

use super::off_canvas_tests::{
    empty_board_app, left_press, left_release, moved_to, send_board, with_main_window,
};
use super::window_input::WindowInput;
use crate::app::{Message, Signex};
use crate::pcb_canvas::{PcbCanvasMsg, PcbCanvasState};

const MIDDLE: Point = Point::new(400.0, 300.0);

/// An empty board tab, active, with no tool armed, and the main window.
fn board_app() -> (Signex, iced::window::Id) {
    with_main_window(empty_board_app())
}

/// Whether the listener would send a second update for a left release the
/// canvas left with `status` in the main window.
fn passed_on(status: Status, main: iced::window::Id) -> bool {
    WindowInput::LeftButtonReleased.is_passed_on(status, main, Some(main))
}

/// A board press at `MIDDLE`, then the pointer at each of `path`; the
/// release at the last point, as the board canvas leaves it.
fn board_gesture(app: &Signex, path: &[Point], cancel: bool) -> (Option<Message>, Status) {
    let mut state = PcbCanvasState::default();
    gesture_on(app, &mut state, path, cancel)
}

/// [`board_gesture`] on a canvas state the caller keeps across gestures.
fn gesture_on(
    app: &Signex,
    state: &mut PcbCanvasState,
    path: &[Point],
    cancel: bool,
) -> (Option<Message>, Status) {
    send_board(app, state, moved_to(MIDDLE), MIDDLE);
    send_board(app, state, left_press(), MIDDLE);
    let mut at = MIDDLE;
    for &point in path {
        send_board(app, state, moved_to(point), point);
        at = point;
    }
    if cancel {
        // Esc drops the box before the release.
        app.interaction_state.pcb_canvas.cancel_marquee();
    }
    send_board(app, state, left_release(), at)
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

#[test]
fn a_board_double_click_release_sends_no_listener_message() {
    let (app, main) = board_app();
    let mut state = PcbCanvasState::default();
    gesture_on(&app, &mut state, &[], false);
    let (message, status) = gesture_on(&app, &mut state, &[], false);
    assert!(
        matches!(
            message,
            Some(Message::PcbCanvas(PcbCanvasMsg::DoubleClicked { .. }))
        ),
        "precondition: the second click is a double-click: {message:?}"
    );
    assert!(!passed_on(status, main), "no second update for the release");
}
