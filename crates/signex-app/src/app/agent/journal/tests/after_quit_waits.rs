//! #4229 (review): a line collected by the quit waits only for its own
//! project's earlier work, fixed when it was collected: not for a close of
//! its project that waits on it, not for another project, and a line
//! collected while the quit already waits is written without the limit.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::super::Journal;
use super::super::queue::QuitFlush;
use super::super::tests_support::{loaded, queue_line_for};
use super::lock_held::lock_held_elsewhere;
use super::rebind::{Scene, edit_line, scene};
use super::rename_wait::{commands_in, run_later};
use crate::app::handlers::menu::export::settle;

/// The limit the flushes get: long, so a wait that runs into it is told
/// from one that ended because its turn came.
pub(super) const LIMIT: Duration = Duration::from_secs(8);

/// Well inside [`LIMIT`]: a flush that ends within it did not wait for it.
const WELL_BEFORE: Duration = Duration::from_secs(4);

/// The quit's flush of both queues, taken now, run on a thread: what it
/// says, sent once it ends.
fn quit_on_thread(scene: &mut Scene) -> mpsc::Receiver<Vec<String>> {
    run_quit(quit_takes(scene))
}

/// What the quit takes, from both queues; its flush not run yet.
pub(super) fn quit_takes(scene: &mut Scene) -> QuitFlush {
    let admission = scene.app.agent.admission_journal.take_for_quit();
    scene.app.agent.journal.take_for_quit().and(admission)
}

/// `flush` run on a thread: what it says, sent once it ends.
pub(super) fn run_quit(flush: QuitFlush) -> mpsc::Receiver<Vec<String>> {
    let (ended, said) = mpsc::channel();
    std::thread::spawn(move || ended.send(flush.run_within(LIMIT)).ok());
    said
}

/// `project`'s close flush, run on a thread; one with nothing to wait for
/// or write ends at once, saying nothing.
fn close_on_thread(scene: &mut Scene) -> mpsc::Receiver<Vec<String>> {
    let project = scene.project;
    let mut taken = scene.app.agent.journal.take_project(project);
    taken.extend(scene.app.agent.admission_journal.take_project(project));
    let flush = (scene.app.agent.journal).close_flush(project, taken);
    let (ended, said) = mpsc::channel();
    std::thread::spawn(move || {
        let said = flush.map(|flush| flush.run_within(LIMIT));
        ended.send(said.unwrap_or_default()).ok()
    });
    said
}

/// Whether `command` is in the edits journal of `dir` within
/// [`WELL_BEFORE`], looked for every few milliseconds.
fn written_soon(dir: &Path, command: &str) -> bool {
    let tries = WELL_BEFORE.as_millis() / 20;
    (0..tries).any(|_| {
        let found = !commands_in(dir, &[command]).is_empty();
        if !found {
            std::thread::sleep(Duration::from_millis(20));
        }
        found
    })
}

/// a. A line collected by the quit, then its project's close, the two
/// flushes at once: neither waits for the other, the line is written and
/// nothing is said.
#[test]
fn a_close_and_the_quit_do_not_wait_on_each_other_for_a_collected_line() {
    let mut scene = scene();
    let quit = quit_takes(&mut scene);
    let _never_run = scene.line("late");
    let close = close_on_thread(&mut scene);
    let quit = run_quit(quit);

    let closed = close.recv_timeout(WELL_BEFORE);
    let quitted = quit.recv_timeout(WELL_BEFORE);

    assert_eq!(
        closed.as_deref(),
        Ok(&[][..]),
        "the close ended, said nothing"
    );
    assert_eq!(
        quitted.as_deref(),
        Ok(&[][..]),
        "the quit ended, said nothing"
    );
    assert_eq!(commands_in(&scene.old, &["late"]), ["late"]);
}

/// b. Another project's write blocked on its lock does not hold back a
/// line of this project collected by the quit.
#[test]
fn a_collected_line_does_not_wait_for_another_projects_blocked_write() {
    let mut scene = scene();
    let other_dir = tempfile::tempdir().unwrap();
    let other = loaded(&mut scene.app, &other_dir.path().join("Other.snxprj"));
    let bind = scene.app.bind_project_root(other, other_dir.path());
    settle(&mut scene.app, bind);
    let first = queue_line_for(&mut scene.app, other, Journal::Edits, edit_line("first"));
    settle(&mut scene.app, first);
    let held = lock_held_elsewhere(other_dir.path());
    let blocked = queue_line_for(&mut scene.app, other, Journal::Edits, edit_line("blocked"));
    let blocked = run_later(blocked);
    let quit = quit_on_thread(&mut scene);
    let _never_run = scene.line("late");

    let written = written_soon(&scene.old, "late");

    drop(held);
    blocked.join().expect("the blocked write ended");
    quit.recv_timeout(LIMIT).expect("the quit ended");
    assert!(
        written,
        "the line was written while the other project was blocked"
    );
}

/// c. A close of the project that began before the quit and still waits
/// for a blocked write: a line collected after it is written after the
/// close's lines.
#[test]
fn a_collected_line_is_written_after_the_lines_of_a_close_begun_before() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    let in_flight = scene.line("in-flight");
    scene.held(scene.project, "closing");
    let in_flight = run_later(in_flight);
    let close = close_on_thread(&mut scene);
    let quit = quit_on_thread(&mut scene);
    let _never_run = scene.line("late");

    drop(held);

    in_flight.join().expect("the write in flight ended");
    close.recv_timeout(LIMIT).expect("the close ended");
    quit.recv_timeout(LIMIT).expect("the quit ended");
    let all = ["in-flight", "closing", "late"];
    assert_eq!(commands_in(&scene.old, &all), all);
}

/// d. A line collected while the quit already waits (here for a bind hold
/// of the project) is written without waiting for the limit.
#[test]
fn a_line_collected_while_the_quit_waits_is_written_soon() {
    let mut scene = scene();
    let hold = scene.app.agent.journal.hold_for_bind(scene.project);
    let quit = quit_on_thread(&mut scene);
    let _never_run = scene.line("late");

    let written = written_soon(&scene.old, "late");

    drop(hold);
    quit.recv_timeout(LIMIT).expect("the quit ended");
    assert!(written, "the line was written while the quit still waited");
}

/// e. A project closed after the quit took the lines: its line collected
/// for the quit is written by its own close, before its root is released,
/// and nothing is said.
#[test]
fn a_line_collected_before_its_projects_close_is_written_before_the_release() {
    let mut scene = scene();
    let quit = quit_takes(&mut scene);
    let _never_run = scene.line("late");

    let release = (scene.app.release_project_root(scene.project)).expect("a bound root");
    settle(&mut scene.app, release);
    let said = run_quit(quit).recv_timeout(LIMIT).expect("the quit ended");

    assert_eq!(commands_in(&scene.old, &["late"]), ["late"]);
    assert!(said.is_empty(), "{said:?}");
}
