//! #3474: a new board, or a board opened with no view of its own yet, fits
//! to its outline when its tab first shows, through the Fit All path
//! (`PcbCanvas::fit_to_board`).

use std::path::{Path, PathBuf};

use iced::{Point, Rectangle, Size};
use signex_types::pcb::PcbBoard;

use crate::app::{FileMsg, Message, Signex};

/// A new two-layer board: no outline and nothing on it yet.
fn new_board() -> PcbBoard {
    signex_types::project::SetupProfile::Standard
        .rules_on(2)
        .new_board()
}

/// The empty board area the canvas draws for a board with no outline.
fn empty_area() -> Rectangle {
    let (min, max) = signex_types::pcb_origin::EMPTY_BOARD_AREA;
    Rectangle::new(
        Point::new(min.x as f32, min.y as f32),
        Size::new((max.x - min.x) as f32, (max.y - min.y) as f32),
    )
}

fn open(app: &mut Signex, path: &Path, board: PcbBoard) {
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.to_path_buf(),
        title: "board".to_string(),
        result: Ok(Box::new(board)),
    }));
}

/// A board with no outline and nothing on it fits the empty board area the
/// canvas draws, instead of staying at 100 % in the corner.
#[test]
fn a_new_board_queues_a_fit_to_its_area() {
    let (mut app, _t) = Signex::new();
    let path = PathBuf::from("/w/fit/new.snxpcb");
    open(&mut app, &path, new_board());
    assert!(app.has_active_pcb());
    assert_eq!(
        app.interaction_state.pcb_canvas.pending_fit.get(),
        Some(empty_area())
    );
}

/// Fit All on that board takes the same path and frames the same area.
#[test]
fn fit_all_on_an_empty_board_frames_its_area() {
    let (mut app, _t) = Signex::new();
    open(&mut app, &PathBuf::from("/w/fit/all.snxpcb"), new_board());
    app.interaction_state.pcb_canvas.pending_fit.set(None);
    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::FitAll));
    assert_eq!(
        app.interaction_state.pcb_canvas.pending_fit.get(),
        Some(empty_area())
    );
}

/// A board opened behind another tab fits when its tab first shows; coming
/// back to it later keeps the view the person left.
#[test]
fn a_board_opened_behind_fits_when_its_tab_first_shows() {
    let (mut app, _t) = Signex::new();
    let front = PathBuf::from("/w/fit/front.snxpcb");
    let behind = PathBuf::from("/w/fit/behind.snxpcb");
    open(&mut app, &front, new_board());
    app.open_pcb_tab_behind(behind.clone(), "behind".to_string(), new_board());
    assert!(app.interaction_state.boards_awaiting_fit.contains(&behind));
    app.interaction_state.pcb_canvas.pending_fit.set(None);

    assert!(app.activate_tab_for_path(&behind));
    assert_eq!(
        app.interaction_state.pcb_canvas.pending_fit.get(),
        Some(empty_area()),
        "the first show fits"
    );
    assert!(app.interaction_state.boards_awaiting_fit.is_empty());

    app.interaction_state.pcb_canvas.pending_fit.set(None);
    assert!(app.activate_tab_for_path(&front));
    assert!(app.activate_tab_for_path(&behind));
    assert_eq!(
        app.interaction_state.pcb_canvas.pending_fit.get(),
        None,
        "a second show keeps the view"
    );
}
