//! #3971: switching tabs or closing one while a board job runs leaves no
//! job stuck. A result for a board out of view is dropped (its counts
//! kept), the board in view starts its own job, and a closed board's job
//! lands unused, its owed Repour report gone with the tab. Driven through
//! `Signex::update`; the jobs are run here and landed through it.

use std::path::Path;

use super::pcb_board_job_panel_tests::{board_of_pours, repour_line};
use super::pcb_board_job_tests::{active_key, app, land_jobs, land_jobs_of, open};
use crate::app::state::poured_board;
use crate::app::{Message, Signex, TabKind, UiMsg};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::tab_bar::TabMessage;
use crate::test_scope::OwnLines;

pub(super) fn tab_of(app: &Signex, path: &Path) -> usize {
    let tabs = &app.document_state.tabs;
    (tabs.iter())
        .position(|tab| tab.path == path && matches!(tab.kind, TabKind::Pcb))
        .expect("the board's tab")
}

#[test]
fn switching_away_and_back_mid_job_runs_the_job_of_the_board_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let (a, b) = (dir.path().join("a.snxpcb"), dir.path().join("b.snxpcb"));
    let _job_a = open(&mut app, &a, poured_board());
    let key_a = active_key(&app);
    let _job_b = open(&mut app, &b, poured_board());
    let key_b = active_key(&app);
    assert_eq!(key_b.0, b, "B is in view");
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.job_in_flight(&a) && ratsnest.job_in_flight(&b));

    // A's job lands while B is in view: dropped, its counts kept.
    land_jobs_of(&mut app, &a);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(!ratsnest.job_in_flight(&a), "not stuck");
    assert!(ratsnest.job_in_flight(&b), "B's job still runs");
    assert!(ratsnest.fills_for(&key_a).is_none());
    assert!(ratsnest.counts_for(&a, key_a.1).is_some());

    // Back to A: a job for A's revision starts, and lands.
    let _back = app.update(Message::Tab {
        window_id: main,
        msg: TabMessage::Select(tab_of(&app, &a)),
    });
    assert_eq!(active_key(&app), key_a);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.job_of(&a).map(|(at, _)| at), Some(key_a.1));
    land_jobs_of(&mut app, &a);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.fills_for(&key_a).is_some());

    // B's first job lands out of view: dropped, nothing stuck.
    land_jobs_of(&mut app, &b);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(!ratsnest.job_in_flight(&b));
    assert!(ratsnest.fills_for(&key_a).is_some(), "A stays held");
    assert!(ratsnest.counts_for(&b, key_b.1).is_some());
}

#[test]
fn closing_a_board_mid_job_drops_its_result_and_its_owed_report() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, poured_board());
    land_jobs(&mut app);
    app.repour_board_in_view(false);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.owes_report(&path), "the report waits for the job");
    assert!(ratsnest.job_in_flight(&path));

    let _closed = app.close_tab_now(tab_of(&app, &path));
    assert!(app.document_state.tabs.iter().all(|tab| tab.path != path));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(!ratsnest.owes_report(&path), "the report went with the tab");
    land_jobs(&mut app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(!ratsnest.job_in_flight(&path), "nothing stuck");
    assert!(!ratsnest.owes_report(&path));
    assert!(app.active_board_work_key().is_none(), "no job for it again");
}

/// Closing the board's Polygon Manager tab keeps the report owed for the
/// board, whose tab stays open: it is said when the job lands.
#[test]
fn closing_the_polygon_manager_keeps_the_report_owed_for_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, board_of_pours(11));
    land_jobs(&mut app);
    let said = repour_line(&app, &path);
    let words = said.replace(['\u{2068}', '\u{2069}'], "");
    assert!(words.contains("11 polygon pours"), "{said}");
    // The report is said when the job lands through `update`, on this thread.
    let caught = OwnLines::begin();
    app.repour_board_in_view(false);
    let _held = app.update(Message::Ui(UiMsg::Noop));

    let id = AppCommandId::new("polygon_manager").unwrap();
    let _shown = app.update(Message::Menu(MenuMessage::Command(id)));
    let tabs = &app.document_state.tabs;
    let page = (tabs.iter())
        .position(|tab| tab.path == path && tab.kind.is_polygon_manager())
        .expect("the Polygon Manager tab");
    let _closed = app.close_tab_now(page);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.owes_report(&path), "kept");
    assert_eq!(caught.count(&said), 0, "not before the job lands");

    land_jobs(&mut app);
    assert!(!app.interaction_state.pcb_ratsnest.owes_report(&path));
    assert_eq!(caught.count(&said), 1, "said when the job landed");
}

/// Closing the board tab drops the report owed for it, though its Polygon
/// Manager tab is still open at that moment: a later reopen says nothing.
#[test]
fn closing_the_board_with_its_polygon_manager_open_drops_the_report() {
    // A report would be said as a job lands through `update`, on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _opened = open(&mut app, &path, board_of_pours(13));
    land_jobs(&mut app);
    let said = repour_line(&app, &path);
    let words = said.replace(['\u{2068}', '\u{2069}'], "");
    assert!(words.contains("13 polygon pours"), "{said}");
    app.repour_board_in_view(false);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let id = AppCommandId::new("polygon_manager").unwrap();
    let _shown = app.update(Message::Menu(MenuMessage::Command(id)));
    assert!(app.interaction_state.pcb_ratsnest.owes_report(&path));

    let _closed = app.close_tab_now(tab_of(&app, &path));
    assert!(
        !app.interaction_state.pcb_ratsnest.owes_report(&path),
        "the report went with the board"
    );
    land_jobs(&mut app);

    let _reopened = open(&mut app, &path, board_of_pours(13));
    land_jobs(&mut app);
    assert!(
        app.current_pour_fills(&path).is_some(),
        "the reopen's job landed"
    );
    assert_eq!(caught.count(&said), 0, "and said no report");
}

/// A Repour of one board, then of another while the first's job runs,
/// owes each board its own report: each is said once its job lands with
/// its board in view, neither lost to the other.
#[test]
fn repours_of_two_boards_each_say_their_own_report() {
    // Both reports are said as jobs land through `update`, on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let (a, b) = (dir.path().join("a.snxpcb"), dir.path().join("b.snxpcb"));
    let _job_a = open(&mut app, &a, board_of_pours(15));
    land_jobs(&mut app);
    let said_a = repour_line(&app, &a);
    let words = said_a.replace(['\u{2068}', '\u{2069}'], "");
    assert!(words.contains("15 polygon pours"), "{said_a}");
    app.repour_board_in_view(false);
    let _repour_a = app.update(Message::Ui(UiMsg::Noop));

    let _job_b = open(&mut app, &b, board_of_pours(17));
    let said_b = repour_line(&app, &b);
    let words = said_b.replace(['\u{2068}', '\u{2069}'], "");
    assert!(words.contains("17 polygon pours"), "{said_b}");
    app.repour_board_in_view(false);
    let _repour_b = app.update(Message::Ui(UiMsg::Noop));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.owes_report(&a), "A's report is kept");
    assert!(ratsnest.owes_report(&b));

    land_jobs_of(&mut app, &b);
    assert_eq!(caught.count(&said_b), 1, "B's report, its job landed");
    assert!(!app.interaction_state.pcb_ratsnest.owes_report(&b));
    assert!(app.interaction_state.pcb_ratsnest.owes_report(&a));
    assert_eq!(caught.count(&said_a), 0, "A's waits for A's job");

    let _back = app.update(Message::Tab {
        window_id: main,
        msg: TabMessage::Select(tab_of(&app, &a)),
    });
    land_jobs_of(&mut app, &a);
    assert_eq!(caught.count(&said_a), 1, "A's report, its job landed");
    assert!(!app.interaction_state.pcb_ratsnest.owes_report(&a));
    assert_eq!(caught.count(&said_b), 1);
}
