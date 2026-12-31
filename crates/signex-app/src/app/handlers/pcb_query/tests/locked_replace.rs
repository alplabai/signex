//! What Replace does with a locked footprint on a board today: its text is
//! written like that of any other, unlike a locked object on a sheet.

use super::{R1, R2, app_with, board, footprint, run};
use crate::app::{Message, OverlayMsg};
use crate::find_replace::FindReplaceMsg;

#[test]
fn replace_all_on_a_board_writes_a_locked_footprint_too() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut board = board();
    board.footprints[0].locked = true;
    assert_eq!(board.footprints[0].uuid, R1);
    let (mut app, path) = app_with(dir.path(), board);
    let _ = app.update(Message::Overlay(OverlayMsg::OpenReplace));

    for msg in [
        FindReplaceMsg::QueryChanged("10k".into()),
        FindReplaceMsg::ReplacementChanged("4k7".into()),
        FindReplaceMsg::ReplaceAll,
    ] {
        let _ = app.update(Message::FindReplaceMsg(msg));
    }

    let locked = footprint(&app, &path, R1);
    assert_eq!(locked.value, "4k7");
    assert!(locked.locked, "the lock itself stays");
    assert_eq!(footprint(&app, &path, R2).value, "4k7");
    run(&mut app, "undo");
    assert_eq!(footprint(&app, &path, R1).value, "10k", "one step");
    assert_eq!(footprint(&app, &path, R2).value, "10k");
}
