//! #3399: the fixture's person is at work as real input leaves them. Their
//! wire in progress is the one a first click begins, so it ends the way a
//! person ends a wire, and the tests that hold work for it hold real work.

use super::app_at_work;
use crate::app::command::queries::tests::path;
use crate::app::{Message, ToolMessage};

#[test]
fn the_fixtures_wire_is_the_one_a_first_click_begins_and_the_person_can_end_it() {
    let mut app = app_at_work();
    let b = path("b.snxsch");
    let state = &app.interaction_state;
    let canvas = state.active_canvas();
    assert!(state.wire_drawing, "a wire is begun");
    assert_eq!(state.wire_window, state.acting_window, "in the main window");
    assert!(canvas.drawing_mode);
    assert_eq!(state.wire_points, canvas.wire_preview);
    assert_eq!(state.wire_points.len(), 1, "the first click's point");
    let busy = app.person_busy_on(&b).unwrap_or_default();
    assert!(busy.contains("drawing"), "{busy}");

    let _ = app.update(Message::Tool(ToolMessage::CancelDrawing));
    assert!(!app.is_drawing_on(&b));
    let busy = app.person_busy_on(&b).unwrap_or_default();
    assert!(!busy.contains("drawing"), "the person ended it: {busy}");
}
