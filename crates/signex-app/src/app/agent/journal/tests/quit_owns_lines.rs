//! #4229 (final review): every line not started has one owner while the
//! quit runs. The quit's own writes count as running, so a line queued
//! while they wait is still written; a close takes all of its project's
//! lines not started, those the quit took included, and writes them in
//! the order they were queued.

use std::time::Duration;

use super::super::queue::QuitFlush;
use super::after_quit_waits::{LIMIT, quit_takes, run_quit};
use super::lock_held::lock_held_elsewhere;
use super::rebind::{Scene, scene};
use super::rename_wait::{close, commands_in, deliver, run_later};
use crate::app::handlers::menu::export::settle;

/// Long enough for the quit's flush to have begun its writes.
const WHILE_IT_WRITES: Duration = Duration::from_millis(500);

/// The close's limit here: a close that waits for a line nobody writes
/// runs into it.
const CLOSE_LIMIT: Duration = Duration::from_secs(1);

/// `project`'s close flush of both queues, run here within `limit`: what
/// it said.
fn close_within(scene: &mut Scene, limit: Duration) -> Vec<String> {
    let project = scene.project;
    let mut taken = scene.app.agent.journal.take_project(project);
    taken.extend(scene.app.agent.admission_journal.take_project(project));
    let flush = (scene.app.agent.journal).close_flush(project, taken);
    flush
        .map(|flush| flush.run_within(limit))
        .unwrap_or_default()
}

/// The lock is held elsewhere while the quit's flush runs; `first` is the
/// one line `quit` (what the quit takes) leaves it to write. A line queued
/// while that write waits is written after it once the lock is free, and
/// nothing is said.
fn a_late_line_is_written_behind(first: &str, quit: impl FnOnce(&mut Scene) -> QuitFlush) {
    let mut scene = scene();
    let said = scene.said_for_old();
    let held = lock_held_elsewhere(&scene.old);
    let quit = run_quit(quit(&mut scene));
    std::thread::sleep(WHILE_IT_WRITES);
    let late = scene.line("late");
    settle(&mut scene.app, late);
    std::thread::sleep(WHILE_IT_WRITES);

    drop(held);
    let quitted = quit.recv_timeout(LIMIT).expect("the quit ended");

    assert!(quitted.is_empty(), "{quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    assert_eq!(commands_in(&scene.old, &[first, "late"]), [first, "late"]);
}

/// a. A line the quit took, blocked on the lock: a line queued while it
/// waits, with no bind hold, is written after it.
#[test]
fn a_line_queued_while_the_quits_taken_line_waits_for_the_lock_is_written() {
    a_late_line_is_written_behind("taken", |scene| {
        scene.held(scene.project, "taken");
        quit_takes(scene)
    });
}

/// a'. Nothing taken, one line collected and blocked on the lock: the
/// same.
#[test]
fn a_line_queued_while_the_quits_collected_line_waits_for_the_lock_is_written() {
    a_late_line_is_written_behind("collected", |scene| {
        let quit = quit_takes(scene);
        let _never_run = scene.line("collected");
        quit
    });
}

/// b. The quit took a line, its flush has not run (an earlier quit step
/// is slow); a line is queued, then the project closes. The close writes
/// both, in order, and says nothing (no write was running); the quit's
/// flush later says nothing and writes nothing twice.
#[test]
fn a_close_before_the_quits_flush_writes_the_lines_the_quit_took() {
    let mut scene = scene();
    let said = scene.said_for_old();
    let in_flight = scene.line("in-flight");
    let _behind = scene.line("behind");
    let quit = quit_takes(&mut scene);
    deliver(&mut scene, run_later(in_flight));
    let _never_run = scene.line("late");

    let closed = close_within(&mut scene, CLOSE_LIMIT);
    let quitted = quit.run_within(LIMIT);

    assert!(closed.is_empty(), "the close said nothing: {closed:?}");
    assert!(quitted.is_empty(), "the quit said nothing: {quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all = ["before", "in-flight", "behind", "late"];
    assert_eq!(commands_in(&scene.old, &all), all);
}

/// How many lines wait behind the lock in [`a_backlog_is_written_by_one_job_per_project`].
const BACKLOG: usize = 300;

/// A backlog of lines taken by the quit while the lock is held elsewhere:
/// one quit job for the project at a time writes them all, in order, once
/// the lock is free, and nothing is said.
#[test]
fn a_backlog_is_written_by_one_job_per_project() {
    let mut scene = scene();
    let said = scene.said_for_old();
    let held = lock_held_elsewhere(&scene.old);
    let commands: Vec<String> = (0..BACKLOG).map(|line| format!("line-{line}")).collect();
    for command in &commands {
        scene.held(scene.project, command);
    }
    let quit = run_quit(quit_takes(&mut scene));
    std::thread::sleep(WHILE_IT_WRITES);

    drop(held);
    let quitted = quit.recv_timeout(LIMIT).expect("the quit ended");

    assert!(quitted.is_empty(), "{quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all: Vec<&str> = commands.iter().map(String::as_str).collect();
    assert_eq!(commands_in(&scene.old, &all), all);
    let most = scene.app.agent.journal.most_quit_jobs(scene.project);
    assert_eq!(most, 1, "quit jobs alive at once for the project");
}

/// A line queued while the project's quit job runs, then the project's
/// close: the close takes it, and it is written once, in order.
#[test]
fn a_line_queued_while_its_projects_quit_job_runs_is_written_once_by_the_close() {
    let mut scene = scene();
    let said = scene.said_for_old();
    let held = lock_held_elsewhere(&scene.old);
    scene.held(scene.project, "taken");
    let quit = run_quit(quit_takes(&mut scene));
    std::thread::sleep(WHILE_IT_WRITES);
    let _never_run = scene.line("late");
    let closing = std::thread::scope(|scope| {
        let closing = scope.spawn(|| {
            std::thread::sleep(WHILE_IT_WRITES);
            drop(held);
        });
        let closed = close_within(&mut scene, LIMIT);
        closing.join().expect("the lock was let go");
        closed
    });
    let quitted = quit.recv_timeout(LIMIT).expect("the quit ended");

    assert!(closing.is_empty(), "the close said nothing: {closing:?}");
    assert!(quitted.is_empty(), "the quit said nothing: {quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    let all = ["before", "taken", "late"];
    assert_eq!(commands_in(&scene.old, &all), all);
    let most = scene.app.agent.journal.most_quit_jobs(scene.project);
    assert_eq!(
        most, 1,
        "the line waited for the next job, not one of its own"
    );
}

/// c. A line collected for the quit, then a rename whose lines wait, then
/// the close before the move: the close writes the older collected line
/// before the one that waited for the rename.
#[test]
fn a_close_writes_a_collected_line_before_a_newer_line_waiting_for_the_rename() {
    let mut scene = scene();
    let said = scene.said_for_old();
    let quit = quit_takes(&mut scene);
    let _never_run = scene.line("collected");
    let rename = scene.submit();
    let waiting = scene.line("waiting");
    settle(&mut scene.app, waiting);

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);
    let quitted = quit.run_within(LIMIT);

    let all = ["before", "collected", "waiting"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert!(quitted.is_empty(), "{quitted:?}");
    assert_eq!(scene.said_for_old(), said, "nothing was said");
    settle(&mut scene.app, rename);
}
