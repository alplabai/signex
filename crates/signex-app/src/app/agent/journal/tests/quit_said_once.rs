//! IO grant series S5a review: what the quit says of lines it did not
//! write. A close's failures are said once whether or not a quit overlaps
//! it; a line still waiting for its bind at the quit's end is said once as
//! not written, not as a write still running.

use std::time::Duration;

use super::lock_held::{lock_held_elsewhere, not_written, quit_within_limit};
use super::rebind::{scene, unbound_scene};
use super::rename_wait::run_later;
use crate::app::handlers::menu::export::settle;

/// A close's job ended and its answer not yet handled when the quit runs:
/// the quit says the close's failures, and the answer handled after it
/// says nothing more.
#[test]
fn a_closes_failures_are_said_by_a_quit_that_runs_before_its_answer() {
    let mut scene = scene();
    scene.app.agent.close_journal_wait = Duration::from_millis(300);
    let held = lock_held_elsewhere(&scene.old);
    scene.held(scene.project, "closing");
    let close = (scene.app.release_project_root(scene.project)).expect("a bound root");
    let answer = run_later(close).join().expect("the close ran");

    let said = quit_within_limit(&mut scene).expect("the quit ended");

    drop(held);
    let before = scene.said_for_old();
    for message in answer {
        let task = scene.app.update(message);
        settle(&mut scene.app, task);
    }
    assert_eq!(not_written(&said, &scene.old), 1, "{said:?}");
    assert_eq!(scene.said_for_old() - before, 0, "said once, by the quit");
}

/// A line waiting at the quit for a bind that never answers: said once as
/// not written; no write is said as still running, as none began.
#[test]
fn a_line_waiting_at_quit_for_a_bind_that_never_answers_is_said_as_not_written() {
    let mut scene = unbound_scene();
    let _never_run = (scene.app).bind_project_root(scene.project, &scene.old);
    let _waits = scene.line("waits");
    assert!(
        scene.app.agent.journal_waiting.contains_key(&scene.project),
        "it waits for the bind"
    );

    let said = quit_within_limit(&mut scene).expect("the quit ended");

    assert_eq!(not_written(&said, &scene.old), 1, "{said:?}");
    assert!(
        !said.iter().any(|line| line.contains("still running")),
        "{said:?}"
    );
}
