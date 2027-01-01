//! #4259: a board edit made through `Signex::update` after the check moves
//! the board on, so a Generate after it states not checked.

use pcb_geom::ItemRef;
use signex_types::output_job::DrcStatus;

use super::last_drc_status;
use super::pcb_drc_results_tests::board_app;
use super::pcb_drc_status_tests::checked;
use crate::app::{EditMsg, Message};

#[test]
fn a_board_edit_after_the_check_states_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    checked(&mut app, &path, Vec::new());
    let first = last_drc_status(&app, &path);
    assert!(matches!(first, DrcStatus::Checked(_)), "{first:?}");
    let board = app.document_state.pcb_board(&path).expect("the board");
    let track = board.segments.last().expect("a track").uuid;
    let before = app.board_revision(&path);

    app.select_pcb_items(&[ItemRef::Track(track)]);
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));

    let board = app.document_state.pcb_board(&path).expect("the board");
    assert!(board.segments.iter().all(|s| s.uuid != track), "deleted");
    assert_ne!(app.board_revision(&path), before, "the board moved on");
    assert_eq!(last_drc_status(&app, &path), DrcStatus::NotChecked);
}
