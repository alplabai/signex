//! #3496 (Caner, 2026-12-03) — the pointer past a canvas edge: over a dock
//! panel or outside the window, a tool armed or a drag live pans each
//! canvas kind, faster further out; the pointer listener keeps the last
//! speed once the pointer leaves the window and a click or Esc stops it;
//! a release seen anywhere ends a drag; a text input with the keyboard
//! pauses the pan.

use std::path::PathBuf;

use iced::widget::canvas::Program as _;
use iced::{Event, Point, Rectangle, mouse};

use super::tests::{
    RIGHT_BAND, SIZE, bare_app, board_app, footprint_app, sheet_point, sheet_with_pointer,
    symbol_app, tick,
};
use super::window_input::WindowInput;
use super::{EdgePanMsg, EdgePanSpeed};
use crate::app::{InputMsg, Message, Signex, Tool};
use crate::canvas::{CanvasEvent, CanvasState, SchematicCanvas};
use crate::pcb_canvas::{PcbCanvas, PcbCanvasState};

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: SIZE.width,
    height: SIZE.height,
};
/// Over a dock panel right of the canvas, 20 and 200 px past its edge.
const NEAR_PAST: Point = Point {
    x: SIZE.width + 20.0,
    y: RIGHT_BAND.y,
};
const FAR_PAST: Point = Point {
    x: SIZE.width + 200.0,
    y: RIGHT_BAND.y,
};

/// The pointer at `at` on the link of the canvas the edge pan works on, as
/// that canvas writes it at its window origin.
fn point_at(app: &Signex, at: Point) {
    let surface = app.edge_pan_surface().expect("a canvas that pans");
    app.edge_pan_link(surface)
        .expect("its link")
        .observe(Some(at), SIZE);
}

/// The rightward step of the next tick; zero while none would pan.
fn step_x(app: &Signex) -> f32 {
    app.edge_pan_motion().map_or(0.0, |(_, _, (x, _))| x)
}

/// With the pointer 20 px, then 200 px past the right edge, each tick pans
/// right, and the second further. `view_x` grows as the view pans right.
fn pans_right_faster_further_out(mut app: Signex, view_x: fn(&Signex) -> f32) {
    point_at(&app, NEAR_PAST);
    let near = step_x(&app);
    let before = view_x(&app);
    tick(&mut app);
    let near_moved = view_x(&app) - before;

    point_at(&app, FAR_PAST);
    let far = step_x(&app);
    let before = view_x(&app);
    tick(&mut app);
    let far_moved = view_x(&app) - before;

    assert!(near > 0.0 && far > near, "steps: {far} > {near} > 0");
    assert!(
        near_moved > 0.0,
        "20 px past did not pan right: {near_moved}"
    );
    assert!(
        far_moved > near_moved,
        "200 px past ({far_moved}) is not faster than 20 px past ({near_moved})"
    );
}

#[test]
fn a_wire_with_the_pointer_over_the_dock_pans_the_sheet_right_faster_further_out() {
    let app = sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND));
    pans_right_faster_further_out(app, |app| sheet_point(app, RIGHT_BAND).x);
}

/// The issue's "the PCB route tool auto-pans": Track routes.
#[test]
fn the_board_route_tool_over_the_dock_pans_the_board_right_faster_further_out() {
    pans_right_faster_further_out(board_app(), |app| {
        let canvas = &app.interaction_state.pcb_canvas;
        canvas.screen_to_world(RIGHT_BAND, Rectangle::default()).x as f32
    });
}

#[test]
fn a_symbol_tool_over_the_dock_pans_the_symbol_right_faster_further_out() {
    let (app, _) = symbol_app();
    pans_right_faster_further_out(app, |app| {
        let editor = app.active_symbol_document().expect("the symbol tab");
        -editor.gui.camera.offset.x
    });
}

#[test]
fn a_footprint_tool_over_the_dock_owes_its_canvas_a_pan_right_faster_further_out() {
    let (app, _) = footprint_app();
    pans_right_faster_further_out(app, |app| {
        let editor = app.active_footprint_editor().expect("the footprint tab");
        -editor.gui.state.edge_pan.owed_pan().0
    });
}

/// What follows the pointer stays on the canvas: the readout reads the
/// point under the canvas's right edge, not one under the dock.
#[test]
fn the_placement_point_is_held_at_the_canvas_edge_while_the_pointer_is_over_the_dock() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(FAR_PAST));

    tick(&mut app);

    let edge = sheet_point(&app, RIGHT_BAND);
    assert!((app.ui_state.cursor_x - f64::from(edge.x)).abs() < 1e-3);
    assert!((app.ui_state.cursor_y - f64::from(edge.y)).abs() < 1e-3);
}

#[test]
fn with_no_tool_and_no_drag_the_pointer_over_the_dock_pans_nothing() {
    let mut sheet = sheet_with_pointer(Tool::Select, Some(FAR_PAST));
    let before = sheet_point(&sheet, RIGHT_BAND);
    assert!(sheet.edge_pan_motion().is_none());
    assert!(sheet.edge_pan_armed_surface().is_none(), "no listener");
    tick(&mut sheet);
    assert_eq!(sheet_point(&sheet, RIGHT_BAND), before);

    let board = empty_board_app();
    point_at(&board, FAR_PAST);
    assert!(board.edge_pan_motion().is_none(), "the board pans");
}

#[test]
fn with_the_preference_off_the_pointer_past_the_edge_pans_nothing() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(FAR_PAST));
    app.ui_state.edge_pan.enabled = false;
    assert!(app.edge_pan_motion().is_none());
    assert!(app.edge_pan_armed_surface().is_none(), "no listener");
}

/// The Slow / Medium / Fast preference scales the speed past the edge as
/// it does at the edge.
#[test]
fn the_speed_preference_scales_the_pan_past_the_edge() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(FAR_PAST));
    let mut steps = Vec::new();
    for speed in EdgePanSpeed::ALL {
        app.ui_state.edge_pan.speed = *speed;
        steps.push(step_x(&app));
    }
    assert!(steps[0] > 0.0 && steps[1] > steps[0] && steps[2] > steps[1]);
    app.ui_state.edge_pan.speed = EdgePanSpeed::Fast;
    point_at(&app, Point::new(SIZE.width, RIGHT_BAND.y));
    let at_edge = step_x(&app);
    assert!(
        (steps[2] - 4.0 * at_edge).abs() < 1e-3,
        "200 px past is four times the edge speed: {} vs {at_edge}",
        steps[2]
    );
}

#[test]
fn esc_ends_the_tool_and_the_pan_past_the_edge() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(FAR_PAST));
    assert!(app.edge_pan_motion().is_some(), "precondition");
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.edge_pan_motion().is_none());
}

// ── The pointer listener ─────────────────────────────────────────────

pub(super) fn with_main_window(mut app: Signex) -> (Signex, iced::window::Id) {
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    (app, main)
}

fn heard(app: &mut Signex, window: iced::window::Id, input: WindowInput) {
    let msg = EdgePanMsg::WindowInputSeen { window, input };
    let _ = app.update(Message::CanvasEvent(CanvasEvent::EdgePan(msg)));
}

/// The listener maps the window events the edge pan reads and no others.
#[test]
fn the_listener_passes_on_the_pointer_the_buttons_and_the_keys() {
    use iced::keyboard::{Key, key::Named};
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: FAR_PAST });
    assert_eq!(
        WindowInput::from_event(&moved),
        Some(WindowInput::PointerMoved(FAR_PAST))
    );
    let left = Event::Mouse(mouse::Event::CursorLeft);
    assert_eq!(
        WindowInput::from_event(&left),
        Some(WindowInput::PointerLeft)
    );
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    assert_eq!(
        WindowInput::from_event(&release),
        Some(WindowInput::LeftButtonReleased)
    );
    let right_release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right));
    assert_eq!(WindowInput::from_event(&right_release), None);
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));
    assert_eq!(
        WindowInput::from_event(&press),
        Some(WindowInput::ButtonPressed)
    );
    let key = |key: Key| {
        Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        })
    };
    assert_eq!(
        WindowInput::from_event(&key(Key::Named(Named::Escape))),
        Some(WindowInput::EscapePressed)
    );
    assert_eq!(
        WindowInput::from_event(&key(Key::Character("a".into()))),
        Some(WindowInput::KeyPressed)
    );
}

/// The listener carries the pointer past the edge though no canvas event
/// saw it (an overlay over the dock took the move).
#[test]
fn the_listener_carries_the_pointer_over_the_dock_to_the_canvas() {
    let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND)));
    let in_band = step_x(&app);
    heard(&mut app, main, WindowInput::PointerMoved(FAR_PAST));
    assert!(step_x(&app) > in_band, "the listener's pointer is read");

    let other = iced::window::Id::unique();
    heard(&mut app, other, WindowInput::PointerMoved(RIGHT_BAND));
    let pointer = app.interaction_state.active_canvas().edge_pan.pointer();
    assert_eq!(
        pointer.map(|p| p.at),
        Some(FAR_PAST),
        "another window's pointer is not the main canvas's"
    );
}

/// Outside the window: the last speed and direction hold until the pointer
/// returns, a click or Esc.
#[test]
fn leaving_the_window_keeps_the_last_speed_until_a_click_or_esc() {
    for stop in [WindowInput::ButtonPressed, WindowInput::EscapePressed] {
        let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Wire, Some(RIGHT_BAND)));
        heard(&mut app, main, WindowInput::PointerMoved(FAR_PAST));
        let last = step_x(&app);
        heard(&mut app, main, WindowInput::PointerLeft);
        assert_eq!(step_x(&app), last, "the last speed holds");
        let before = sheet_point(&app, RIGHT_BAND);
        tick(&mut app);
        assert!(sheet_point(&app, RIGHT_BAND).x > before.x, "it pans on");

        heard(&mut app, main, stop);
        assert!(app.edge_pan_motion().is_none(), "{stop:?} stops it");
        assert_eq!(
            app.interaction_state.current_tool,
            Tool::Wire,
            "the tool stays armed"
        );
    }
}

/// The pointer left the main window for a floating panel's window: a click
/// there stops the pan it left running.
#[test]
fn a_click_in_another_window_stops_the_pan_left_running() {
    let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Wire, Some(FAR_PAST)));
    heard(&mut app, main, WindowInput::PointerLeft);
    assert!(app.edge_pan_motion().is_some(), "precondition: it pans on");
    let panel_window = iced::window::Id::unique();
    heard(&mut app, panel_window, WindowInput::ButtonPressed);
    assert!(app.edge_pan_motion().is_none());
}

#[test]
fn the_pointer_coming_back_after_leaving_the_window_is_a_pointer_again() {
    let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Wire, Some(FAR_PAST)));
    heard(&mut app, main, WindowInput::PointerLeft);
    heard(&mut app, main, WindowInput::PointerMoved(RIGHT_BAND));
    heard(&mut app, main, WindowInput::ButtonPressed);
    assert!(
        app.edge_pan_motion().is_some(),
        "a click inside the window is the tool's"
    );
}

// ── Drags: the sheet's box select, the board's marquee ───────────────

fn send_sheet(app: &Signex, state: &mut CanvasState, event: Event, at: Point) {
    let _ = sheet_status(app, state, event, at);
}

/// Send `event` to the board canvas; the message it published and the
/// status it left the event with, as the listener would see it.
pub(super) fn send_board(
    app: &Signex,
    state: &mut PcbCanvasState,
    event: Event,
    at: Point,
) -> (Option<Message>, iced::event::Status) {
    let canvas: &PcbCanvas = &app.interaction_state.pcb_canvas;
    let cursor = mouse::Cursor::Available(at);
    canvas.update(state, &event, BOUNDS, cursor).map_or(
        (None, iced::event::Status::Ignored),
        |action| {
            let (message, _, status) = action.into_inner();
            (message, status)
        },
    )
}

pub(super) fn moved_to(at: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position: at })
}

pub(super) fn left_press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
}

/// An empty board tab, active, with no tool armed.
pub(super) fn empty_board_app() -> Signex {
    let mut app = bare_app();
    let board = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "footprints": []
    }))
    .expect("an empty board");
    app.open_pcb_tab(PathBuf::from("edge.snxpcb"), "edge".into(), board);
    assert!(app.interaction_state.pcb_tool.is_none(), "precondition");
    app
}

/// A box select dragged past the canvas over the dock pans the sheet; the
/// release, seen only by the listener, ends it.
#[test]
fn a_box_select_dragged_over_the_dock_pans_the_sheet_until_the_release() {
    let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Select, None));
    let mut state = CanvasState::default();
    let middle = Point::new(400.0, 300.0);
    // The first event may take a fit the canvas still owed.
    send_sheet(&app, &mut state, moved_to(middle), middle);
    send_sheet(&app, &mut state, left_press(), middle);
    send_sheet(
        &app,
        &mut state,
        moved_to(Point::new(450.0, 330.0)),
        Point::new(450.0, 330.0),
    );
    assert!(
        app.interaction_state.active_canvas().edge_pan.is_dragging(),
        "precondition: the box is being dragged"
    );
    send_sheet(&app, &mut state, moved_to(FAR_PAST), FAR_PAST);
    assert!(step_x(&app) > 0.0, "the box select pans");
    let before = sheet_point(&app, RIGHT_BAND);
    tick(&mut app);
    assert!(sheet_point(&app, RIGHT_BAND).x > before.x);

    heard(&mut app, main, WindowInput::LeftButtonReleased);
    assert!(app.edge_pan_motion().is_none(), "the release ends it");
}

/// A marquee on the board dragged over the dock pans the board; the
/// release, seen only by the listener, ends it.
#[test]
fn a_board_marquee_dragged_over_the_dock_pans_the_board_until_the_release() {
    let (mut app, main) = with_main_window(empty_board_app());
    let mut state = PcbCanvasState::default();
    let middle = Point::new(400.0, 300.0);
    send_board(&app, &mut state, moved_to(middle), middle);
    send_board(&app, &mut state, left_press(), middle);
    send_board(
        &app,
        &mut state,
        moved_to(Point::new(450.0, 330.0)),
        Point::new(450.0, 330.0),
    );
    assert!(
        app.interaction_state.pcb_canvas.is_marqueeing(),
        "precondition: the marquee is out"
    );
    send_board(&app, &mut state, moved_to(FAR_PAST), FAR_PAST);
    assert!(step_x(&app) > 0.0, "the marquee pans");
    let world_x = |app: &Signex| {
        let canvas = &app.interaction_state.pcb_canvas;
        canvas.screen_to_world(RIGHT_BAND, Rectangle::default()).x
    };
    let before = world_x(&app);
    tick(&mut app);
    assert!(world_x(&app) > before, "the board did not pan right");

    heard(&mut app, main, WindowInput::LeftButtonReleased);
    assert!(app.edge_pan_motion().is_none(), "the release ends it");
}

pub(super) fn left_release() -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
}

/// Send `event` to the sheet canvas and return the status its action left
/// the event with, as the listener would see it.
fn sheet_status(
    app: &Signex,
    state: &mut CanvasState,
    event: Event,
    at: Point,
) -> iced::event::Status {
    let main = app.ui_state.main_window_id.expect("the main window");
    let canvas = SchematicCanvas::new(
        app.interaction_state.active_canvas(),
        app.canvas_view_prefs(main),
    );
    let cursor = mouse::Cursor::Available(at);
    canvas
        .update(state, &event, BOUNDS, cursor)
        .map_or(iced::event::Status::Ignored, |action| action.into_inner().2)
}

/// #3976: a release no widget took in the main window reached the canvas,
/// which marks the drag released, so the listener sends no message for it.
#[test]
fn a_release_the_canvas_sees_ends_the_drag_with_no_listener_message() {
    let (app, main) = with_main_window(sheet_with_pointer(Tool::Select, None));
    let mut state = CanvasState::default();
    let middle = Point::new(400.0, 300.0);
    send_sheet(&app, &mut state, moved_to(middle), middle);
    send_sheet(&app, &mut state, left_press(), middle);
    send_sheet(&app, &mut state, moved_to(RIGHT_BAND), RIGHT_BAND);
    let link = &app.interaction_state.active_canvas().edge_pan;
    assert!(step_x(&app) > 0.0, "precondition: the box select pans");
    let status = sheet_status(&app, &mut state, left_release(), RIGHT_BAND);
    assert!(app.edge_pan_motion().is_none(), "the release ends it");
    assert!(!link.drag_held(true), "a drag the app reads ends too");
    assert!(
        !WindowInput::LeftButtonReleased.is_passed_on(status, main, Some(main)),
        "no second update for the release"
    );

    // The board's link; its release statuses are in `release_status_tests`.
    let (app, _) = with_main_window(empty_board_app());
    let mut state = PcbCanvasState::default();
    send_board(&app, &mut state, moved_to(middle), middle);
    send_board(&app, &mut state, left_press(), middle);
    send_board(&app, &mut state, moved_to(RIGHT_BAND), RIGHT_BAND);
    send_board(&app, &mut state, left_release(), RIGHT_BAND);
    let link = &app.interaction_state.pcb_canvas.edge_pan;
    assert!(!link.drag_held(true), "the board's carry or marquee ends");
}

/// #3976: a release a widget took before the canvas, or one in another
/// window, still reaches the app and stops the pan; other input always does.
#[test]
fn a_release_the_canvas_may_not_see_still_stops_the_pan() {
    use iced::event::Status;
    let (mut app, main) = with_main_window(sheet_with_pointer(Tool::Select, None));
    let other = iced::window::Id::unique();
    let release = WindowInput::LeftButtonReleased;
    assert!(release.is_passed_on(Status::Captured, main, Some(main)));
    assert!(release.is_passed_on(Status::Ignored, other, Some(main)));
    assert!(release.is_passed_on(Status::Ignored, main, None));
    let press = WindowInput::ButtonPressed;
    assert!(press.is_passed_on(Status::Ignored, main, Some(main)));

    let mut state = CanvasState::default();
    let middle = Point::new(400.0, 300.0);
    send_sheet(&app, &mut state, moved_to(middle), middle);
    send_sheet(&app, &mut state, left_press(), middle);
    // The box starts inside the canvas, as in the dock test above.
    let inside = Point::new(450.0, 330.0);
    send_sheet(&app, &mut state, moved_to(inside), inside);
    send_sheet(&app, &mut state, moved_to(FAR_PAST), FAR_PAST);
    assert!(step_x(&app) > 0.0, "precondition: the box select pans");
    heard(&mut app, other, release);
    assert!(app.edge_pan_motion().is_none(), "the release ends it");
}

// ── The text-input guard ─────────────────────────────────────────────

fn text_focus(app: &mut Signex, focused: bool) {
    let msg = EdgePanMsg::TextFocusProbed(focused);
    let _ = app.update(Message::CanvasEvent(CanvasEvent::EdgePan(msg)));
}

/// A safety guard, not a rule change: typing in a panel field never pans,
/// and the pan comes back once the field lets the keyboard go.
#[test]
fn a_text_input_with_the_keyboard_pauses_the_pan() {
    let mut app = sheet_with_pointer(Tool::Wire, Some(FAR_PAST));
    text_focus(&mut app, true);
    assert!(app.edge_pan_motion().is_none(), "typing pans");
    assert!(
        app.edge_pan_step().is_some(),
        "the timer runs on, so it can probe again"
    );
    let before = sheet_point(&app, RIGHT_BAND);
    tick(&mut app);
    assert_eq!(sheet_point(&app, RIGHT_BAND), before);

    text_focus(&mut app, false);
    assert!(app.edge_pan_motion().is_some(), "the pan comes back");
}
