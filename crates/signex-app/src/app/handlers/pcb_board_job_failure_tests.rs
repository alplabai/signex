//! #3971: a board job that fails (a panic in the worker) leaves the fills
//! of its revision unavailable. Nothing fills them in `update` instead: the
//! GUI pour report says they are unavailable, and Messages says once that
//! the job failed, for the revision in view only. Repour tries again.
//! Driven through `Signex::update`.

use signex_i18n::{ids, t};

use super::pcb_board_job_tests::{active_key, app, land_jobs, move_u1, open, status};
use crate::app::state::{JobTicket, poured_board};
use crate::app::{Message, PcbMsg, Signex, UiMsg};
use crate::diagnostics::logged_count;

/// Fail the job in flight for the board in view through `update`.
pub(super) fn fail_job(app: &mut Signex, reason: &str) {
    let key = active_key(app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let (revision, job) = ratsnest.job_of(&key.0).expect("a job in flight");
    assert_eq!(revision, key.1, "the job of the revision in view");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key,
        job,
        result: Err(reason.into()),
        ticket: JobTicket::default(),
    }));
}

#[test]
fn a_failed_job_says_so_once_and_leaves_the_fills_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _never_run = open(&mut app, &path, poured_board());
    let key = active_key(&app);
    let reason = "worker panicked (#3971 failure test)";
    assert_eq!(logged_count(reason), 0);

    fail_job(&mut app, reason);
    assert_eq!(logged_count(reason), 1, "said once");
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(
        ratsnest.fills_for(&key).is_none(),
        "nothing filled in update"
    );
    assert!(
        !ratsnest.job_in_flight(&path),
        "not started again by itself"
    );
    assert_eq!(status(&app, main), None, "no longer updating");
    assert!(!app.document_view.panel_ctx.polygons_updating);
    assert!(app.current_pour_fills(&path).is_none());

    // Later updates neither retry nor say it again.
    let _ = app.update(Message::Ui(UiMsg::Noop));
    assert!(!app.interaction_state.pcb_ratsnest.job_in_flight(&path));
    assert_eq!(logged_count(reason), 1);

    // The GUI report says the fills are unavailable and fills nothing.
    // The line names this test's own board path: no other test logs it.
    let board = path.display().to_string();
    let unavailable =
        t!(app.ui_state.i18n, ids::PCB_POUR_UNAVAILABLE, "board" => board).into_string();
    assert_eq!(logged_count(&unavailable), 0);
    app.report_pours(&path, None);
    assert_eq!(logged_count(&unavailable), 1);
    assert!(app.interaction_state.pcb_ratsnest.fills_for(&key).is_none());

    // Repour tries again, as a job, and its result lands.
    app.repour_board_in_view(false);
    let _again = app.update(Message::Ui(UiMsg::Noop));
    assert!(app.interaction_state.pcb_ratsnest.job_in_flight(&path));
    land_jobs(&mut app);
    assert!(app.current_pour_fills(&path).is_some(), "filled at last");
    assert!(!app.interaction_state.pcb_ratsnest.owes_report(&path));
}

/// The job of a revision no longer in view fails quietly: the job of the
/// revision in view runs next.
#[test]
fn a_failed_job_of_an_older_revision_is_not_said_and_the_next_job_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _never_run = open(&mut app, &path, poured_board());
    let opened = active_key(&app);
    let reason = "worker panicked (#3971 older revision test)";
    assert_eq!(logged_count(reason), 0);
    move_u1(&mut app, &path, 12.0);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let (_, job) = ratsnest.job_of(&path).expect("the opened board's job");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key: opened,
        job,
        result: Err(reason.into()),
        ticket: JobTicket::default(),
    }));
    assert_eq!(logged_count(reason), 0, "not the revision in view");
    // The landing's own update started the job of the revision in view.
    let _next = app.update(Message::Ui(UiMsg::Noop));
    let key = active_key(&app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.job_of(&path).map(|(at, _)| at), Some(key.1));
    land_jobs(&mut app);
    assert!(app.current_pour_fills(&path).is_some());
}
