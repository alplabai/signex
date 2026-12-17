//! #3971: a board job whose task is dropped before it lands (a driver past
//! its time budget) leaves no board waiting. The next `update` frees the
//! board's slot and starts the job again, and the next edit starts its own.
//! Driven through `Signex::update`.

use std::time::Duration;

use super::pcb_board_job_panel_tests::board_of_pours;
use super::pcb_board_job_tests::{active_key, app, land_jobs, move_u1, open};
use crate::app::state::poured_board;
use crate::app::{Message, UiMsg};
use crate::task_driver::{DriveError, DriverLimits, TaskDriver};

#[test]
fn a_job_whose_task_was_dropped_unlanded_is_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    drop(open(&mut app, &path, poured_board()));
    let key = active_key(&app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let (_, dropped) = ratsnest.job_of(&path).expect("the open's job");
    assert!(!ratsnest.job_runs_for(&key), "its task is gone");

    let _held = app.update(Message::Ui(UiMsg::Noop));
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let (revision, again) = ratsnest.job_of(&path).expect("a job again");
    assert_eq!(revision, key.1);
    assert_ne!(again, dropped, "a new job, not the dropped one");
    assert_eq!(ratsnest.jobs_started(), 2);
    assert!(ratsnest.job_runs_for(&key));

    land_jobs(&mut app);
    assert!(app.current_pour_fills(&path).is_some(), "filled");
}

/// A driver that times out drops the job's task with the rest of the
/// chain; the board is not stuck: the next edit starts a job, and it lands.
#[test]
fn a_settle_that_times_out_leaves_no_job_stuck() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    // Enough pours that the job cannot finish within the budget.
    let opened = open(&mut app, &path, board_of_pours(40));
    let opened_key = active_key(&app);
    let mut driver = TaskDriver::with_limits(DriverLimits {
        max_messages: 100_000,
        max_duration: Duration::ZERO,
    });
    let settled = driver.settle(&mut app, opened);
    assert!(
        matches!(settled, Err(DriveError::TimedOut(_))),
        "{settled:?}"
    );
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.fills_for(&opened_key).is_none(), "it never landed");
    assert!(!ratsnest.job_runs_for(&opened_key), "and holds nothing");

    move_u1(&mut app, &path, 12.0);
    let _held = app.update(Message::Ui(UiMsg::Noop));
    let key = active_key(&app);
    assert!(key.1 > opened_key.1);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert_eq!(ratsnest.job_of(&path).map(|(at, _)| at), Some(key.1));
    assert!(ratsnest.job_runs_for(&key));

    land_jobs(&mut app);
    assert!(
        app.current_pour_fills(&path).is_some(),
        "the edit's job landed"
    );
}
