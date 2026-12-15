//! #3946: a fast mouse over the board builds no queue. Hover moves wait for
//! the frame, which reports the newest place once; a held button, a key and
//! the frame itself see the pointer where it is.

use iced::keyboard::{Event as KeyEvent, Key, Location, Modifiers};
use iced::{Event, Point, Rectangle, mouse};

use super::*;

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 300.0,
};

struct Rig {
    canvas: PcbCanvas,
    state: PcbCanvasState,
}

/// What `event` with the pointer at `at` makes the canvas do: its message, if
/// any, and whether it asks for a frame.
fn send(rig: &mut Rig, event: Event, at: Point) -> (Option<Message>, bool) {
    let cursor = mouse::Cursor::Available(at);
    let action = canvas::Program::update(&rig.canvas, &mut rig.state, &event, BOUNDS, cursor);
    let Some(action) = action else {
        return (None, false);
    };
    let (message, redraw, _) = action.into_inner();
    (message, redraw == iced::window::RedrawRequest::NextFrame)
}

fn rig() -> Rig {
    Rig {
        canvas: PcbCanvas::new(),
        state: PcbCanvasState::default(),
    }
}

fn moved(position: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position })
}

fn redraw() -> Event {
    Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))
}

/// The board point a report names, if `message` is one.
fn reported(message: Option<Message>) -> Option<signex_types::pcb::Point> {
    match message? {
        Message::PcbCanvas(PcbCanvasMsg::PointerMoved { at, .. }) => Some(at),
        other => panic!("not a pointer report: {other:?}"),
    }
}

#[test]
fn a_burst_of_hover_moves_is_reported_first_and_then_by_the_frame() {
    let mut rig = rig();
    let places: Vec<Point> = (0..100)
        .map(|n| Point::new(10.0 + n as f32, 50.0))
        .collect();
    // The first is reported at once, as a single move always was.
    let (message, _) = send(&mut rig, moved(places[0]), places[0]);
    let first = rig.canvas.screen_to_world(places[0], BOUNDS);
    assert_eq!(reported(message), Some(first));
    for at in &places[1..] {
        let (message, asks) = send(&mut rig, moved(*at), *at);
        assert!(
            message.is_none(),
            "a message for a hover move before the frame"
        );
        assert!(asks, "no frame asked for");
    }
    let last = *places.last().expect("moves");
    // The pointer stopped: the frame after the next one reports the place.
    let (message, asks) = send(&mut rig, redraw(), last);
    assert!(
        message.is_none() && asks,
        "the first frame waits for one more"
    );
    let (message, _) = send(&mut rig, redraw(), last);
    let newest = rig.canvas.screen_to_world(last, BOUNDS);
    assert_eq!(reported(message), Some(newest));
    // Once: the next frame has nothing to report.
    assert_eq!(send(&mut rig, redraw(), last).0.map(|_| ()), None);
}

/// While the pointer keeps moving, each frame costs one report: the first
/// move after it, with the newest place.
#[test]
fn a_moving_pointer_is_reported_once_a_frame() {
    let mut rig = rig();
    let mut reports = 0;
    for frame in 0..10 {
        for step in 0..3 {
            let at = Point::new(10.0 + (frame * 3 + step) as f32, 50.0);
            reports += usize::from(send(&mut rig, moved(at), at).0.is_some());
        }
        reports += usize::from(send(&mut rig, redraw(), Point::ORIGIN).0.is_some());
    }
    assert_eq!(reports, 10);
}

#[test]
fn a_key_sees_the_newest_place() {
    let mut rig = rig();
    let at = Point::new(120.0, 80.0);
    let first = Point::new(110.0, 80.0);
    let _ = send(&mut rig, moved(first), first);
    let _ = send(&mut rig, moved(at), at);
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
    let (message, _) = send(&mut rig, key, at);
    assert_eq!(
        reported(message),
        Some(rig.canvas.screen_to_world(at, BOUNDS))
    );
    assert_eq!(send(&mut rig, redraw(), at).0.map(|_| ()), None);
}

/// The pointer leaves with a place waiting: the place goes out first, so X/Y
/// and the hover end where the pointer left.
#[test]
fn leaving_reports_the_newest_place_first() {
    let mut rig = rig();
    let at = Point::new(120.0, 80.0);
    let first = Point::new(110.0, 80.0);
    let _ = send(&mut rig, moved(first), first);
    let _ = send(&mut rig, moved(at), at);
    let (message, _) = send(&mut rig, Event::Mouse(mouse::Event::CursorLeft), at);
    assert_eq!(
        reported(message),
        Some(rig.canvas.screen_to_world(at, BOUNDS))
    );
    assert_eq!(send(&mut rig, redraw(), at).0.map(|_| ()), None, "once");
}

#[test]
fn a_held_button_reports_every_move() {
    let mut rig = rig();
    let at = Point::new(100.0, 80.0);
    let pressed = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let _ = send(&mut rig, pressed, at);
    for x in [101.0, 102.0, 103.0] {
        let to = Point::new(x, 80.0);
        let (message, _) = send(&mut rig, moved(to), to);
        assert_eq!(
            reported(message),
            Some(rig.canvas.screen_to_world(to, BOUNDS))
        );
    }
}

/// A press during a burst: a place it sends is the newest, and no place from
/// before the press comes after the drag's.
#[test]
fn a_press_reports_the_newest_place_first() {
    let mut rig = rig();
    let (a, b, d) = (
        Point::new(100.0, 80.0),
        Point::new(110.0, 80.0),
        Point::new(200.0, 160.0),
    );
    let _ = send(&mut rig, moved(a), a);
    let _ = send(&mut rig, moved(b), b);
    let pressed = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let mut places = Vec::new();
    if let (Some(Message::PcbCanvas(PcbCanvasMsg::PointerMoved { at, .. })), _) =
        send(&mut rig, pressed, b)
    {
        assert_eq!(
            at,
            rig.canvas.screen_to_world(b, BOUNDS),
            "the newest place"
        );
    }
    let mut keep = |message: Option<Message>| {
        if let Some(Message::PcbCanvas(PcbCanvasMsg::PointerMoved { at, .. })) = message {
            places.push(at);
        }
    };
    keep(send(&mut rig, moved(d), d).0);
    for _ in 0..3 {
        keep(send(&mut rig, redraw(), d).0);
    }
    let dragged = rig.canvas.screen_to_world(d, BOUNDS);
    assert_eq!(places.last(), Some(&dragged), "{places:?}");
    assert!(
        places.iter().all(|at| *at == dragged),
        "an old place: {places:?}"
    );
}

/// An edge pan replays the still pointer at each of its frames: each frame
/// reports the board place now under it, so X/Y and hover keep up.
#[test]
fn each_edge_pan_frame_reports_the_place_under_the_pointer() {
    let mut rig = rig();
    let a = Point::new(100.0, 80.0);
    let _ = send(&mut rig, moved(a), a);
    for _ in 0..3 {
        rig.canvas.pan_by(-20.0, 0.0);
        rig.canvas.edge_pan.mark_view_moved();
        let (message, _) = send(&mut rig, redraw(), a);
        let under = rig.canvas.screen_to_world(a, BOUNDS);
        assert_eq!(reported(message), Some(under), "an edge pan frame lags");
    }
}

/// The board has no leave event of its own when the pointer moves off it
/// within the window: that move reports the place still waiting, so a later
/// one cannot overwrite what another canvas reports.
#[test]
fn moving_off_the_board_reports_the_newest_place() {
    let mut rig = rig();
    let at = Point::new(120.0, 80.0);
    let first = Point::new(110.0, 80.0);
    let _ = send(&mut rig, moved(first), first);
    let _ = send(&mut rig, moved(at), at);
    let off = Point::new(BOUNDS.width + 40.0, 80.0);
    let (message, _) = send(&mut rig, moved(off), off);
    assert_eq!(
        reported(message),
        Some(rig.canvas.screen_to_world(at, BOUNDS))
    );
    for _ in 0..2 {
        assert_eq!(send(&mut rig, redraw(), off).0.map(|_| ()), None, "once");
    }
}
