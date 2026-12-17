//! #3971: a route started while the board job owes its board's fills
//! starts at once; only its ratsnest split waits, and it appears when the
//! job lands. After a failed job the route gets no split at all: nothing
//! fills the board in `update`. Driven through `Signex::update`.

use super::tests::{click, hover, run};
use crate::app::handlers::pcb_board_job_failure_tests::fail_job;
use crate::app::handlers::pcb_board_job_tests::{active_key, app, land_jobs, open};
use crate::app::state::poured_board;

/// U1's net-1 pad, where the route starts.
const PAD: (f64, f64) = (8.0, 10.0);

#[test]
fn a_route_started_while_the_job_runs_gets_its_split_when_the_job_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _held = open(&mut app, &path, poured_board());
    run(&mut app, "place_board_route");
    click(&mut app, PAD.0, PAD.1);
    hover(&mut app, 8.0, 14.0);
    assert!(app.own_board_tool().is_some(), "the route started at once");
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.route_key().is_none(), "its split waits");
    assert!(ratsnest.fills_for(&active_key(&app)).is_none());

    land_jobs(&mut app);
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    let split = ratsnest
        .route_key()
        .expect("the split, once the job landed");
    assert_eq!(split.board, active_key(&app));
    assert_eq!(split.net, 1);
    assert!(ratsnest.route_on(&path).is_some());
}

#[test]
fn a_route_on_a_board_whose_job_failed_gets_no_split() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _main) = app(dir.path());
    let path = dir.path().join("board.snxpcb");
    let _never_run = open(&mut app, &path, poured_board());
    fail_job(&mut app, "worker panicked (#3971 route test)");
    run(&mut app, "place_board_route");
    click(&mut app, PAD.0, PAD.1);
    hover(&mut app, 8.0, 14.0);
    assert!(app.own_board_tool().is_some(), "the route started");
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.route_key().is_none(), "no split");
    assert!(
        ratsnest.fills_for(&active_key(&app)).is_none(),
        "and no fill in update"
    );
}
