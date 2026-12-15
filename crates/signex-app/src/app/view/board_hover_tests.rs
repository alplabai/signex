//! #3946: through the window's own view, a burst of hover moves over the
//! board is reported at its first move and by the frame, and X/Y follows.

use crate::app::{Message, Signex};
use crate::layout_probe::Capture;
use crate::pcb_canvas::PcbCanvasMsg;

const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);

fn reports(sent: &[Message]) -> usize {
    sent.iter()
        .filter(|m| matches!(m, Message::PcbCanvas(PcbCanvasMsg::PointerMoved { .. })))
        .count()
}

#[test]
fn the_frame_after_a_hover_reports_it_and_x_y_follows() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app: Signex = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    app.ui_state.first_run_tour_open = false;
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    let board = crate::app::handlers::document_files::save_async_tests::empty_board();
    app.open_pcb_tab(dir.path().join("b.snxpcb"), "b".into(), board);
    let canvas = app.canvas_bounds();
    let places: Vec<iced::Point> = (0..20)
        .map(|n| iced::Point::new(canvas.center().x + n as f32 * 3.0, canvas.center().y))
        .collect();

    let mut window = Capture::new(app.view(main), WINDOW);
    let _ = window.redraw();
    let first = window.move_to(places[0]);
    assert_eq!(reports(&first), 1, "the first move: {first:?}");
    for at in &places[1..] {
        let sent = window.move_to(*at);
        assert_eq!(reports(&sent), 0, "a report before the frame: {sent:?}");
    }
    // The pointer stopped: the frame after the next one reports the place.
    let sent = window.redraw();
    assert_eq!(reports(&sent), 0, "{sent:?}");
    let sent = window.redraw();
    assert_eq!(reports(&sent), 1, "{sent:?}");
    drop(window);
    let at = sent.iter().find_map(|m| match m {
        Message::PcbCanvas(PcbCanvasMsg::PointerMoved { at, .. }) => Some(*at),
        _ => None,
    });
    let at = at.expect("a report");
    let local = *places.last().expect("places") - iced::Vector::new(canvas.x, canvas.y);
    let newest = app
        .interaction_state
        .pcb_canvas
        .screen_to_world(local, canvas);
    assert_eq!(at, newest, "the newest place");
    for message in sent {
        let _ = app.update(message);
    }
    assert_eq!(
        (app.ui_state.cursor_x, app.ui_state.cursor_y),
        (at.x, at.y),
        "X/Y"
    );
}
