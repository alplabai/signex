//! #2462 — the Compare Board with Schematic dialog's own state: only the
//! newest job lands, a read error reaches Messages and the dialog, a
//! project with nothing to compare refuses with a notice, Close and Esc.
//! The flows over a project on disk are in `tests/regression/compare_board.rs`.

use std::path::PathBuf;

use super::{CompareBoardMsg, CompareBoardState};
use crate::app::update_pcb::Phase;
use crate::app::{Message, Signex};
use crate::test_scope::OwnLines;

fn app_with_state(job: u64) -> Signex {
    let (mut app, _t) = Signex::new();
    let project = app.document_state.mint_project_id();
    let mut state = CompareBoardState::new(
        project,
        "p.snxsch".to_string(),
        PathBuf::from("/w/p.snxpcb"),
    );
    state.job = job;
    state.phase = Phase::Computing;
    app.ui_state.compare_board = Some(Box::new(state));
    app
}

fn read_failed(job: u64, why: &str) -> Message {
    Message::from(CompareBoardMsg::Read {
        job,
        result: Err(why.to_string()),
    })
}

#[test]
fn a_read_error_reaches_messages_and_the_dialog() {
    let needle = "compare-board-test: the root sheet could not be read";
    // Both results are handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_with_state(2);
    let _ = app.update(read_failed(1, "an older job"));
    let state = app.ui_state.compare_board.as_ref().expect("still open");
    assert!(
        matches!(state.phase, Phase::Computing),
        "an older job is dropped"
    );
    let _ = app.update(read_failed(2, needle));
    let state = app.ui_state.compare_board.as_ref().expect("still open");
    assert_eq!(state.failure(), Some(needle));
    assert!(state.report().is_none());
    assert_eq!(caught.count(needle), 1, "Messages says why");
}

/// Update schematic on a footprint row: when Assign Footprints cannot open,
/// Compare stays open and Messages names the part.
#[test]
fn compare_stays_open_when_assign_footprints_is_already_open() {
    let needle = "ZZ-assign-open-1";
    // The hand-over is called directly, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_with_state(1);
    app.ui_state.assign_footprints = Some(Box::new(
        crate::app::assign_footprints::AssignFootprintsState::reading(1, 0),
    ));
    let _ = app.hand_designator_to_assign(needle.to_string());
    assert!(app.ui_state.compare_board.is_some(), "Compare stays");
    assert_eq!(caught.count(needle), 1);
}

#[test]
fn compare_stays_open_when_the_compared_project_has_no_schematic_to_open() {
    let needle = "ZZ-assign-none-1";
    // The hand-over is called directly, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_with_state(1);
    let _ = app.hand_designator_to_assign(needle.to_string());
    assert!(app.ui_state.compare_board.is_some(), "Compare stays");
    assert!(app.ui_state.assign_footprints.is_none(), "nothing opened");
    assert_eq!(caught.count(needle), 1);
}

#[test]
fn a_command_with_no_project_in_view_refuses_with_a_notice() {
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::from(CompareBoardMsg::Requested));
    assert!(app.ui_state.compare_board.is_none(), "no dialog");
    assert!(
        app.document_view.error_notice.is_some(),
        "the notice card says why"
    );
}

#[test]
fn close_drops_the_dialog() {
    let mut app = app_with_state(1);
    let _ = app.update(Message::from(CompareBoardMsg::CloseRequested));
    assert!(app.ui_state.compare_board.is_none());
}

#[test]
fn apply_and_export_wait_for_a_report() {
    let mut app = app_with_state(1);
    let _ = app.update(Message::from(CompareBoardMsg::ApplyRequested));
    let _ = app.update(Message::from(CompareBoardMsg::ExportRequested));
    let state = app.ui_state.compare_board.as_ref().expect("still open");
    assert!(!state.is_confirming());
    assert!(state.error().is_none());
}

#[test]
fn cancel_closes_only_the_confirmation() {
    let mut app = app_with_state(1);
    if let Some(state) = app.ui_state.compare_board.as_mut() {
        state.confirming = true;
    }
    let _ = app.update(Message::from(CompareBoardMsg::ApplyCancelled));
    let state = app
        .ui_state
        .compare_board
        .as_ref()
        .expect("the report stays");
    assert!(!state.is_confirming());
}

#[test]
fn a_kind_chip_filters_and_clears_the_shown_rows_choice() {
    let mut app = app_with_state(1);
    if let Some(state) = app.ui_state.compare_board.as_mut() {
        state.shown_choice = Some(signex_engine::pcb::eco::Direction::Skip);
    }
    let kind = signex_engine::pcb::eco::CompareKind::NetDifference;
    let _ = app.update(Message::from(CompareBoardMsg::KindFilterPicked(Some(kind))));
    let state = app.ui_state.compare_board.as_ref().unwrap();
    assert_eq!(state.filter(), Some(kind));
    assert_eq!(state.shown_choice, None);
}

/// #3489: an Apply refused by a sheet keeps the reason in Messages after a
/// long sheet path, and the dialog shows it. Said directly: reaching a
/// refusing write through the dialog takes a board, a read and picked rows.
#[test]
fn a_refused_apply_says_why_after_a_long_path() {
    use crate::app::sheet_write::SheetWriteRefusal;
    let sheet = crate::diagnostics::long_test_dir().join("compared.snxsch");
    let mut app = app_with_state(1);
    let why = app.sheet_write_refusal_text(SheetWriteRefusal::Busy(sheet.clone()));

    let caught = OwnLines::begin();
    let _task = app.refuse_compare_apply(why.clone());

    assert!(caught.said_whole(&sheet, "is being saved or moved."));
    let state = app.ui_state.compare_board.as_ref().expect("the dialog");
    assert_eq!(state.error.as_deref(), Some(why.as_str()));
}
