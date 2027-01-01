//! #3971: a board job that fails (a panic in the worker) leaves the fills
//! of its revision unavailable. Nothing fills them in `update` instead: the
//! GUI pour report says they are unavailable, and Messages says once that
//! the job failed, for the revision in view only. Repour tries again.
//! Driven through `Signex::update`.

use std::path::PathBuf;

use signex_i18n::{ids, t};

use super::pcb_board_job_tab_tests::tab_of;
use super::pcb_board_job_tests::{active_key, app, land_jobs, move_u1, open, status};
use crate::app::state::{JobTicket, poured_board};
use crate::app::{Message, PcbMsg, Signex, UiMsg};
use crate::diagnostics::{long_test_dir, said_on_this_thread};
use crate::test_scope::OwnLines;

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
    // The failure and the report are handled on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _never_run = open(&mut app, &path, poured_board());
    let key = active_key(&app);
    let reason = "worker panicked (#3971 failure test)";
    assert_eq!(caught.count(reason), 0);

    fail_job(&mut app, reason);
    assert_eq!(caught.count(reason), 1, "said once");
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
    assert_eq!(caught.count(reason), 1);

    // The GUI report says the fills are unavailable and fills nothing.
    // The line names this test's own board path: no other test logs it.
    let board = path.display().to_string();
    let unavailable =
        t!(app.ui_state.i18n, ids::PCB_POUR_UNAVAILABLE, "board" => board).into_string();
    assert_eq!(caught.count(&unavailable), 0);
    app.report_pours(&path, None);
    assert_eq!(caught.count(&unavailable), 1);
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
    // The failure is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _never_run = open(&mut app, &path, poured_board());
    let opened = active_key(&app);
    let reason = "worker panicked (#3971 older revision test)";
    assert_eq!(caught.count(reason), 0);
    move_u1(&mut app, &path, 12.0);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let (_, job) = ratsnest.job_of(&path).expect("the opened board's job");
    let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
        key: opened,
        job,
        result: Err(reason.into()),
        ticket: JobTicket::default(),
    }));
    assert_eq!(caught.count(reason), 0, "not the revision in view");
    // The landing's own update started the job of the revision in view.
    let _next = app.update(Message::Ui(UiMsg::Noop));
    let key = active_key(&app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.job_of(&path).map(|(at, _)| at), Some(key.1));
    land_jobs(&mut app);
    assert!(app.current_pour_fills(&path).is_some());
}

/// Board paths past the 160-byte cut of a log record: a long ASCII one, and
/// multibyte ones whose characters start at each offset within three bytes,
/// so one of them has a character across the cut. Those hang off the root,
/// not the temp folder, whose length would move the cut. None is created.
fn long_board_paths(test: &str) -> Vec<PathBuf> {
    let wide = |pad: &str| PathBuf::from(format!("/{pad}{}", "板".repeat(60)));
    [long_test_dir(), wide("a"), wide("ab"), wide("abc")]
        .into_iter()
        .map(|dir| dir.join(format!("{test}.snxpcb")))
        .collect()
}

/// #4160: after a long path the failed job's line still says why it failed
/// and what to do, once.
#[test]
fn a_failed_job_says_its_reason_and_repour_after_a_long_path() {
    let mut wrong = Vec::new();
    for (case, path) in long_board_paths("failed-job-4160").iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _main) = app(dir.path());
        let _never_run = open(&mut app, path, poured_board());
        let reason = format!("worker panicked (#4160 long path {case})");

        // The failure is handled in `update`, on this thread.
        let caught = OwnLines::begin();
        fail_job(&mut app, &reason);
        let _ = app.update(Message::Ui(UiMsg::Noop));

        let point = format!("could not be updated: {reason}. Repour to try again.");
        let said = (caught.said_whole(path, &point), caught.count(&reason));
        if said != (true, 1) {
            wrong.push((case, said));
        }
    }
    assert!(wrong.is_empty(), "(case, (whole, times said)): {wrong:?}");
}

/// #4160: after a long path the pour report still says the fills are
/// unavailable and what to do, once.
#[test]
fn unavailable_fills_say_repour_after_a_long_path() {
    let mut wrong = Vec::new();
    for (case, path) in long_board_paths("unavailable-fills-4160")
        .iter()
        .enumerate()
    {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _main) = app(dir.path());
        let _never_run = open(&mut app, path, poured_board());
        fail_job(&mut app, "worker panicked (#4160 unavailable)");

        // The report is called directly, on this thread.
        let caught = OwnLines::begin();
        app.report_pours(path, None);

        let point = "are unavailable; Repour to try again";
        let board = path.display().to_string();
        let line = t!(app.ui_state.i18n, ids::PCB_POUR_UNAVAILABLE, "board" => board).into_string();
        let said = (caught.said_whole(path, point), caught.count(&line));
        if said != (true, 1) {
            wrong.push((case, said));
        }
    }
    assert!(wrong.is_empty(), "(case, (whole, times said)): {wrong:?}");
}

/// #4160: the job of a board closed since fails quietly.
#[test]
fn a_failed_job_of_a_closed_board_is_not_said() {
    for (case, path) in long_board_paths("closed-4160").iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _main) = app(dir.path());
        let _never_run = open(&mut app, path, poured_board());
        let key = active_key(&app);
        let ratsnest = &app.interaction_state.pcb_ratsnest;
        let (_, job) = ratsnest.job_of(path).expect("a job in flight");
        let _closed = app.close_tab_now(tab_of(&app, path));
        let reason = format!("worker panicked (#4160 closed {case})");
        let said = said_on_this_thread();
        // The result is handled in `update`, on this thread.
        let caught = OwnLines::begin();

        let _ = app.update(Message::Pcb(PcbMsg::BoardWorkDone {
            key,
            job,
            result: Err(reason.clone()),
            ticket: JobTicket::default(),
        }));

        assert_eq!(said_on_this_thread(), said, "{}", path.display());
        assert_eq!(caught.count(&reason), 0, "{}", path.display());
    }
}
