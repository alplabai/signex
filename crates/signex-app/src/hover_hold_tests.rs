use iced::widget::canvas::Action;

use super::{HoverHold, Seen};

type Hold = HoverHold<i32, String>;

/// What an action publishes, whether it asks for a frame, and whether it
/// captured the event.
fn parts(action: Option<Action<String>>) -> (Option<String>, bool, bool) {
    let Some(action) = action else {
        return (None, false, false);
    };
    let (message, redraw, status) = action.into_inner();
    let asks = redraw != iced::window::RedrawRequest::Wait;
    (message, asks, status == iced::event::Status::Captured)
}

fn report(at: i32) -> String {
    format!("at {at}")
}

fn is_left(message: &String) -> bool {
    message == "left"
}

/// A hover move as the canvas handles it: reported now, or a frame asked.
fn hover(hold: &mut Hold, at: i32) -> (Option<String>, bool, bool) {
    hold.begin(Seen::Other);
    let action = match hold.moved(at, false) {
        Some(at) => Action::publish(report(at)),
        None => Action::request_redraw(),
    };
    parts(hold.finish(Seen::Other, Some(action), report, is_left))
}

fn frame(hold: &mut Hold) -> (Option<String>, bool, bool) {
    hold.begin(Seen::Frame);
    parts(hold.finish(Seen::Frame, None, report, is_left))
}

#[test]
fn a_burst_goes_out_once_a_frame_with_the_newest_place() {
    let mut hold = Hold::default();
    assert_eq!(hover(&mut hold, 1).0.as_deref(), Some("at 1"));
    for at in 2..=5 {
        let (message, asks, _) = hover(&mut hold, at);
        assert_eq!(message, None, "move {at} waits");
        assert!(asks, "move {at} asks for its frame");
    }
    // The frame sends nothing yet; the first move after it the newest place.
    assert_eq!(frame(&mut hold).0, None);
    assert_eq!(hover(&mut hold, 6).0.as_deref(), Some("at 6"));
}

#[test]
fn a_stopped_pointer_is_reported_by_the_frame_after_the_next() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    let (message, asks, _) = frame(&mut hold);
    assert_eq!(message, None);
    assert!(asks, "one more frame, to see that it stopped");
    assert_eq!(frame(&mut hold).0.as_deref(), Some("at 2"));
    assert_eq!(frame(&mut hold), (None, false, false), "once");
}

#[test]
fn held_moves_go_out_every_one() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    for at in 2..=6 {
        assert_eq!(hold.moved(at, true), Some(at));
    }
    // Their place is newer than any that waited: nothing old comes back.
    let _ = frame(&mut hold);
    assert_eq!(frame(&mut hold).0, None);
}

#[test]
fn a_release_lets_the_next_move_out_at_once() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    hold.begin(Seen::Released);
    let _ = hold.finish(Seen::Released, None, report, is_left);
    assert_eq!(hover(&mut hold, 2).0.as_deref(), Some("at 2"));
}

/// A press or a key that sends nothing of its own sends the newest place,
/// with its capture kept.
#[test]
fn a_press_that_sends_nothing_sends_the_newest_place() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    hold.begin(Seen::Reads);
    let pressed = Action::<String>::capture();
    assert_eq!(
        parts(hold.finish(Seen::Reads, Some(pressed), report, is_left)),
        (Some("at 2".into()), false, true)
    );
    assert_eq!(frame(&mut hold), (None, false, false), "once");
}

/// One that sends a message goes out as it is, at once; the place waits on,
/// and a held move after it drops it, being newer.
#[test]
fn a_press_with_a_message_goes_out_as_it_is() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    hold.begin(Seen::Reads);
    let pressed = Action::publish("pressed".to_string()).and_capture();
    assert_eq!(
        parts(hold.finish(Seen::Reads, Some(pressed), report, is_left)),
        (Some("pressed".into()), false, true)
    );
    assert_eq!(hold.moved(9, true), Some(9));
    let _ = frame(&mut hold);
    assert_eq!(frame(&mut hold).0, None, "no older place after the drag");
}

/// Leaving sends the newest place first, then that it left at the frame.
#[test]
fn leaving_sends_the_newest_place_then_that_it_left() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    hold.begin(Seen::Leaves);
    let left = Action::publish("left".to_string());
    assert_eq!(
        parts(hold.finish(Seen::Leaves, Some(left), report, is_left))
            .0
            .as_deref(),
        Some("at 2")
    );
    assert_eq!(frame(&mut hold).0.as_deref(), Some("left"));
    assert_eq!(frame(&mut hold).0, None);
}

/// Back before the frame: it did not leave after all.
#[test]
fn coming_back_before_the_frame_drops_the_leave() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    let left = Action::publish("left".to_string());
    let _ = hold.finish(Seen::Leaves, Some(left), report, is_left);
    let _ = hover(&mut hold, 3);
    let (message, _, _) = frame(&mut hold);
    assert_ne!(message.as_deref(), Some("left"));
}

#[test]
fn with_nothing_waiting_an_event_is_as_the_canvas_gave_it() {
    let mut hold = Hold::default();
    let pressed = Action::publish("pressed".to_string()).and_capture();
    assert_eq!(
        parts(hold.finish(Seen::Reads, Some(pressed), report, is_left)),
        (Some("pressed".into()), false, true)
    );
    let captured = Action::<String>::capture();
    assert_eq!(
        parts(hold.finish(Seen::Other, Some(captured), report, is_left)),
        (None, false, true)
    );
    assert_eq!(
        parts(hold.finish(Seen::Other, None, report, is_left)),
        (None, false, false)
    );
}

/// A drag the canvas handles itself, past the hover: its moves still drop a
/// place that waited.
#[test]
fn a_held_move_drops_a_place_that_waited() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    hold.begin(Seen::HeldMove);
    let dragged = Action::publish("dragged".to_string());
    let _ = hold.finish(Seen::HeldMove, Some(dragged), report, is_left);
    let _ = frame(&mut hold);
    assert_eq!(frame(&mut hold).0, None);
}

/// A leave that resolves something else of the canvas (a fit) sends that at
/// once; the place keeps waiting, and the frames report it.
#[test]
fn another_message_of_a_leave_goes_out_at_once() {
    let mut hold = Hold::default();
    let _ = hover(&mut hold, 1);
    let _ = hover(&mut hold, 2);
    let fitted = Action::publish("fitted".to_string());
    let sent = parts(hold.finish(Seen::Leaves, Some(fitted), report, is_left));
    assert_eq!(sent.0.as_deref(), Some("fitted"));
    let _ = frame(&mut hold);
    assert_eq!(frame(&mut hold).0.as_deref(), Some("at 2"));
}
