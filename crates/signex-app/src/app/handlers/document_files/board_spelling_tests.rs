//! One board document per file (#1149): opens of a board under two spellings
//! of its name, before and after its folder's case rule is known. The rule
//! comes from the probe's message, so no test asks the host's disk.

use std::path::{Path, PathBuf};

use super::save_async_tests::empty_board;
use crate::app::state::project_case::CaseProbeOutcome;
use crate::app::{FileMsg, Message, Signex};

const DIR: &str = "/w/loose-board-spelling";

fn upper() -> PathBuf {
    PathBuf::from(DIR).join("Board.snxpcb")
}

fn lower() -> PathBuf {
    PathBuf::from(DIR).join("board.snxpcb")
}

fn app() -> Signex {
    let (app, _task) = Signex::new();
    app
}

/// `Board.snxpcb` open with unsaved edits, its folder's rule unknown.
fn app_with_dirty_board() -> Signex {
    let mut app = app();
    app.open_pcb_tab(upper(), "Board".into(), empty_board());
    app.document_state.mark_document_dirty(&upper());
    app
}

fn ask_to_open(app: &mut Signex, path: PathBuf) {
    let _read: iced::Task<Message> = app.handle_document_file_opened(Some(path));
}

fn read_lands(app: &mut Signex, path: PathBuf) {
    let _follow_up = app.update(Message::File(FileMsg::PcbOpenFinished {
        title: "Board".to_string(),
        path,
        result: Ok(Box::new(empty_board())),
        disk: None,
    }));
}

fn probe_answers(app: &mut Signex, ignores_case: bool) {
    let _resumed = app.update(Message::File(FileMsg::DirCaseProbed {
        dir: PathBuf::from(DIR),
        answer: CaseProbeOutcome::Decided(ignores_case),
    }));
}

fn held(app: &Signex) -> Vec<PathBuf> {
    app.document_state.held_pcb_paths()
}

fn board_id(app: &Signex, path: &Path) -> uuid::Uuid {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.uuid
}

/// Both spellings asked for before the folder's rule is known: the second
/// waits, whichever of the first read and the probe answers first.
#[test]
fn two_opens_at_once_make_one_board_when_the_folder_ignores_case() {
    for is_probe_first in [true, false] {
        let mut app = app();
        ask_to_open(&mut app, upper());
        ask_to_open(&mut app, lower());
        assert!(app.document_state.dir_case.is_deferred_open(&lower()));

        if is_probe_first {
            probe_answers(&mut app, true);
            read_lands(&mut app, upper());
        } else {
            read_lands(&mut app, upper());
            probe_answers(&mut app, true);
        }

        assert_eq!(held(&app), [upper()], "probe first: {is_probe_first}");
        assert_eq!(app.document_state.tabs.len(), 1);
        assert!(app.document_state.pending_opens.is_empty());
    }
}

#[test]
fn two_opens_at_once_make_two_boards_when_the_folder_keeps_case() {
    let mut app = app();
    ask_to_open(&mut app, upper());
    ask_to_open(&mut app, lower());

    probe_answers(&mut app, false);
    read_lands(&mut app, upper());
    read_lands(&mut app, lower());

    assert_eq!(held(&app), [upper(), lower()], "two files, two boards");
}

/// The open board keeps its unsaved edits: the other spelling shows its tab
/// and reads nothing.
#[test]
fn another_case_of_an_open_unsaved_board_shows_that_board() {
    let mut app = app_with_dirty_board();
    let edited = board_id(&app, &upper());

    ask_to_open(&mut app, lower());
    probe_answers(&mut app, true);

    assert_eq!(held(&app), [upper()]);
    assert_eq!(board_id(&app, &upper()), edited);
    assert!(app.document_state.is_document_dirty(&upper()));
    assert!(app.document_state.pending_opens.is_empty(), "nothing read");
}

/// A board whose tab was closed with unsaved edits comes back with them.
#[test]
fn another_case_of_a_closed_unsaved_board_brings_its_edits_back() {
    let mut app = app_with_dirty_board();
    let edited = board_id(&app, &upper());
    let _closed = app.close_tab_parking_dirty(0);
    assert!(app.document_state.tabs.is_empty());

    ask_to_open(&mut app, lower());
    probe_answers(&mut app, true);

    assert_eq!(held(&app), [upper()]);
    assert!(app.has_tab_for(&upper()), "its tab is back");
    assert_eq!(board_id(&app, &upper()), edited);
    assert!(app.document_state.is_document_dirty(&upper()));
    assert!(app.document_state.pending_opens.is_empty(), "nothing read");
}

/// On a volume that keeps case the closed board stays as it is, and the
/// other file opens beside it.
#[test]
fn another_file_opens_beside_a_closed_unsaved_board_when_the_folder_keeps_case() {
    let mut app = app_with_dirty_board();
    let _closed = app.close_tab_parking_dirty(0);

    ask_to_open(&mut app, lower());
    probe_answers(&mut app, false);
    read_lands(&mut app, lower());

    assert_eq!(held(&app), [upper(), lower()]);
    assert!(app.document_state.is_document_dirty(&upper()));
    assert!(!app.document_state.is_document_dirty(&lower()));
}

/// A board that opens behind the person's tab for an agent meets the same
/// rule, also when the folder's answer is still owed.
#[test]
fn an_open_behind_under_another_case_makes_no_second_board() {
    let mut app = app_with_dirty_board();

    let asked = app.open_document_behind(lower(), true);
    assert!(asked.is_ok(), "the held board is that document");
    probe_answers(&mut app, true);

    assert_eq!(held(&app), [upper()]);
    assert!(app.document_state.pending_opens.is_empty());
}
