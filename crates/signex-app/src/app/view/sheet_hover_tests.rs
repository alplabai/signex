//! #3946: through the window's own view, a fast mouse over the sheet builds
//! no queue. The first move since a frame is reported at once, the moves
//! until the frame only keep their place, and when the pointer stops the
//! frame after the next one reports it. A held button and a key see every
//! move and the newest place.

use iced::keyboard::{Event as KeyEvent, Key, Location, Modifiers};
use iced::mouse::{Button, Event as Mouse};
use iced::{Event, Point, Size};

use crate::app::Message;
use crate::canvas::CanvasEvent;
use crate::canvas::overlay_camera_tests::graphite_app_showing;
use crate::layout_probe::Capture;

const WINDOW: Size = Size::new(1400.0, 900.0);

/// The places the status bar is told, in order.
fn reports(sent: &[Message]) -> Vec<(f32, f32)> {
    sent.iter()
        .filter_map(|m| match m {
            Message::CanvasEvent(CanvasEvent::CursorAt { x, y, .. }) => Some((*x, *y)),
            _ => None,
        })
        .collect()
}

fn places(app: &crate::app::Signex) -> Vec<Point> {
    let canvas = app.canvas_bounds();
    (0..20)
        .map(|n| Point::new(canvas.center().x + n as f32 * 3.0, canvas.center().y))
        .collect()
}

#[test]
fn a_burst_over_the_sheet_is_reported_first_and_when_the_pointer_stops() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.redraw();
    assert_eq!(
        reports(&window.move_to(places[0])).len(),
        1,
        "the first move"
    );
    for at in &places[1..] {
        let sent = window.move_to(*at);
        assert!(
            reports(&sent).is_empty(),
            "a report before the frame: {sent:?}"
        );
    }
    assert!(
        reports(&window.redraw()).is_empty(),
        "the first frame waits"
    );
    let last = reports(&window.redraw());
    assert_eq!(last.len(), 1, "the pointer stopped: {last:?}");
    drop(window);
    let (mut app2, main2) = graphite_app_showing(|_| {});
    app2.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let mut once = Capture::new(app2.view(main2), WINDOW);
    let _ = once.redraw();
    let single = reports(&once.move_to(*places.last().expect("places")));
    assert_eq!(single, last, "the stopped place is the last move's");
}

#[test]
fn a_held_button_and_a_key_see_the_newest_place() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let _ = window.move_to(places[1]);
    let key = Event::Keyboard(KeyEvent::KeyPressed {
        key: Key::Character("m".into()),
        modified_key: Key::Character("m".into()),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some("m".into()),
        repeat: false,
    });
    assert_eq!(reports(&window.send(&[key])).len(), 1, "the key's place");

    let _ = window.redraw();
    let _ = window.send(&[Event::Mouse(Mouse::ButtonPressed(Button::Left))]);
    for at in &places[2..6] {
        let sent = window.move_to(*at);
        assert_eq!(reports(&sent).len(), 1, "a held button's move: {sent:?}");
    }
}

/// A press during a burst: the drag's moves are reported in order, and no
/// place from before the press comes after them.
#[test]
fn no_place_from_before_a_press_comes_after_the_drag() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let before = reports(&window.move_to(places[1]));
    assert!(before.is_empty(), "the second move waits: {before:?}");
    let mut seen = reports(&window.send(&[Event::Mouse(Mouse::ButtonPressed(Button::Left))]));
    let dragged = reports(&window.move_to(places[10]));
    assert_eq!(dragged.len(), 1, "a held button's move");
    seen.extend(&dragged);
    for _ in 0..3 {
        seen.extend(reports(&window.redraw()));
    }
    let at_drag = seen.iter().position(|at| *at == dragged[0]).expect("found");
    assert!(
        seen[at_drag..].iter().all(|at| *at == dragged[0]),
        "an old place came back: {seen:?}"
    );
}

/// Everything the canvas sends for `events`, then two frames, in order.
fn sent_with_frames(window: &mut Capture<'_, Message>, events: &[Event]) -> Vec<Message> {
    let mut sent = window.send(events);
    for _ in 0..2 {
        sent.extend(window.redraw());
    }
    sent
}

/// A right click right after a fast move: the menu opens where the pointer
/// is, not at a place it only passed.
#[test]
fn a_right_click_after_a_fast_move_opens_the_menu_where_the_pointer_is() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let mut sent = window.move_to(places[0]);
    sent.extend(window.move_to(places[12]));
    let right = |pressed| {
        let button = Button::Right;
        Event::Mouse(if pressed {
            Mouse::ButtonPressed(button)
        } else {
            Mouse::ButtonReleased(button)
        })
    };
    sent.extend(sent_with_frames(&mut window, &[right(true), right(false)]));
    drop(window);
    let newest = *reports(&sent).last().expect("a place");
    for message in sent {
        let _ = app.update(message);
    }
    let menu = app.interaction_state.context_menu.as_ref().expect("a menu");
    let (x, y) = menu.world.expect("a place on the sheet");
    assert_eq!((x as f32, y as f32), newest);
    assert_eq!(
        newest,
        reports(&single_move(places[12]))
            .first()
            .copied()
            .expect("one")
    );
}

/// The place one move to `at` reports in a fresh window.
fn single_move(at: Point) -> Vec<Message> {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    window.move_to(at)
}

/// The pointer leaves with a place waiting: the place goes out first, then
/// that the pointer left.
#[test]
fn leaving_reports_the_newest_place_first() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let outside = Point::new(app.canvas_bounds().x - 30.0, places[0].y);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let _ = window.move_to(places[12]);
    let mut sent = window.move_to(outside);
    for _ in 0..2 {
        sent.extend(window.redraw());
    }
    let order: Vec<_> = sent
        .iter()
        .filter_map(|m| match m {
            Message::CanvasEvent(CanvasEvent::CursorAt { x, y, .. }) => Some(Some((*x, *y))),
            Message::CanvasEvent(CanvasEvent::CursorLeft) => Some(None),
            _ => None,
        })
        .collect();
    let newest = reports(&single_move(places[12]));
    assert_eq!(order, [Some(newest[0]), None]);
}

/// The click-click lasso takes a point every few pixels as the pointer
/// moves: with a lasso anchored, every move is reported.
#[test]
fn an_anchored_lasso_sees_every_move() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.lasso_polygon = Some(vec![signex_types::schematic::Point::new(0.0, 0.0)]);
    app.sync_lasso_polygon_to_canvas();
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    for at in &places[..10] {
        let sent = window.move_to(*at);
        assert_eq!(reports(&sent).len(), 1, "a lasso move waited: {sent:?}");
    }
}

/// The lasso armed, its anchoring click and a sweep in one batch: every move
/// of the sweep is reported, though the canvas has not seen the anchor yet.
#[test]
fn a_lasso_anchored_and_swept_in_one_batch_sees_every_move() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.lasso_polygon = Some(Vec::new());
    app.sync_lasso_polygon_to_canvas();
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let mut batch = vec![
        Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ];
    batch.extend(
        places[1..6]
            .iter()
            .map(|&position| Event::Mouse(Mouse::CursorMoved { position })),
    );
    let sent = window.send(&batch);
    assert_eq!(reports(&sent).len(), 5, "{sent:?}");
}

fn a_fit_pending(app: &crate::app::Signex) {
    let canvas = app.interaction_state.active_canvas();
    canvas.pending_fit.set(Some(iced::Rectangle::new(
        Point::new(0.0, 0.0),
        Size::new(50.0, 40.0),
    )));
}

/// A left release that a pending fit takes still ends the press: the moves
/// after it are a hover again, once a frame.
#[test]
fn a_release_a_fit_takes_still_ends_the_press() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let _ = window.send(&[Event::Mouse(Mouse::ButtonPressed(Button::Left))]);
    a_fit_pending(&app);
    let released = window.send(&[Event::Mouse(Mouse::ButtonReleased(Button::Left))]);
    assert!(
        released
            .iter()
            .any(|m| matches!(m, Message::CanvasEvent(CanvasEvent::CursorMoved))),
        "the fit took the release: {released:?}"
    );
    let first = reports(&window.move_to(places[1]));
    assert_eq!(first.len(), 1, "the first move after the release");
    for at in &places[2..8] {
        let sent = window.move_to(*at);
        assert!(
            reports(&sent).is_empty(),
            "a held move after the release: {sent:?}"
        );
    }
}

/// A leave that resolves a pending fit sends the fit at once; the place that
/// waited is still reported by the frames.
#[test]
fn a_leave_that_resolves_a_fit_sends_it_at_once() {
    let (mut app, main) = graphite_app_showing(|_| {});
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let places = places(&app);
    let outside = Point::new(app.canvas_bounds().x - 30.0, places[0].y);
    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let _ = window.move_to(places[0]);
    let waits = reports(&window.move_to(places[12]));
    assert!(waits.is_empty(), "the second move waits: {waits:?}");
    a_fit_pending(&app);
    let left = window.move_to(outside);
    assert!(
        left.iter()
            .any(|m| matches!(m, Message::CanvasEvent(CanvasEvent::CursorMoved))),
        "the fit went out at once: {left:?}"
    );
    let mut later = Vec::new();
    for _ in 0..2 {
        later.extend(reports(&window.redraw()));
    }
    assert_eq!(later.len(), 1, "the place that waited: {later:?}");
}
