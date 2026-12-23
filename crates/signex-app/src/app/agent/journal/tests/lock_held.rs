//! #4223: the quit and a project's close wait at most their limit in total
//! for the journal, also while another process holds its lock. After it, a
//! line whose write had not started is said as not written, and no line is
//! written later (Hakan 2026-12-22).

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::rebind::{Scene, scene};
use super::rename_wait::{commands_in, deliver, run_later};
use crate::app::Message;
use crate::app::agent::AgentMsg;

/// The limit the flushes are given here, so no test waits ten seconds.
const LIMIT: Duration = Duration::from_secs(1);

/// Long enough that a wait with no end is told from one that ended.
const NO_END: Duration = Duration::from_secs(5);

/// Another process's hold on the project's journal lock.
pub(super) fn lock_held_elsewhere(dir: &Path) -> std::fs::File {
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join(".signex/agent-journal.lock"))
        .expect("the lock file of the first line");
    lock.lock().expect("locked");
    lock
}

/// The quit's flush of both queues, run on a thread within [`LIMIT`]: what
/// it said, or `None` when it had not ended within [`NO_END`].
pub(super) fn quit_within_limit(scene: &mut Scene) -> Option<Vec<String>> {
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let (ended, said) = mpsc::channel();
    std::thread::spawn(move || ended.send(flush.run_within(LIMIT)).ok());
    said.recv_timeout(NO_END).ok()
}

pub(super) fn not_written(said: &[String], command_dir: &Path) -> usize {
    let journal = command_dir.join(".signex").join("agent-edits.jsonl");
    (said.iter())
        .filter(|line| {
            line.contains("was not written") && line.contains(&*journal.to_string_lossy())
        })
        .count()
}

/// What the drain tasks' answers said.
fn drained_failures(messages: &[Message]) -> Vec<String> {
    (messages.iter())
        .filter_map(|message| match message {
            Message::Agent(AgentMsg::JournalDrained { failures, .. }) => Some(failures.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// A line taken by the quit, with the lock held elsewhere for longer than
/// the quit waits: the quit ends at its limit, the line is said once as not
/// written, and it is not written once the lock is free.
#[test]
fn a_quit_with_the_journal_locked_elsewhere_ends_at_its_limit() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    scene.held(scene.project, "taken");

    let said = quit_within_limit(&mut scene);

    drop(held);
    let said = said.expect("the quit ended within its limit");
    assert_eq!(not_written(&said, &scene.old), 1, "{said:?}");
    assert!(commands_in(&scene.old, &["taken"]).is_empty());
}

/// An agent connection still open at quit, with the lock held elsewhere:
/// its `closed` line is collected for the quit's flush, not started on its
/// own, so the quit ends within its one limit, says that line once as not
/// written, and then runs what comes after it, the lock still held.
#[test]
fn a_quit_with_a_connection_open_and_the_lock_held_ends_within_its_limit() {
    let mut scene = scene();
    crate::app::agent::journal::tests_support::journals_on(&mut scene.app);
    let opened = scene
        .app
        .update(Message::Agent(AgentMsg::ConnectionOpened { pid: Some(9) }));
    crate::app::handlers::menu::export::settle(&mut scene.app, opened);
    let held = lock_held_elsewhere(&scene.old);
    scene.app.agent.quit_journal_wait = LIMIT;
    let (next_ran, ran) = mpsc::channel();
    let next = iced::Task::perform(async move { next_ran.send(()).ok() }, |_| {
        Message::Ui(crate::app::UiMsg::Noop)
    });

    let quit = run_later(scene.app.wait_for_journal_then(next));
    let ended = ran.recv_timeout(NO_END);

    drop(held);
    let said = drained_failures(&quit.join().expect("the quit ran"));
    assert!(ended.is_ok(), "the quit did not end within its limit");
    let access = scene.old.join(".signex").join("agent-access.jsonl");
    let closed_unsaid = (said.iter())
        .filter(|line| {
            line.contains("was not written") && line.contains(&*access.to_string_lossy())
        })
        .count();
    assert_eq!(closed_unsaid, 1, "{said:?}");
}

/// A write in flight blocked on the lock, and a line behind it the quit
/// took: the write in flight gives up while the quit still waits, and the
/// quit's own answer says both lines as not written, with no write said
/// as still running; the drain task's answer, handled after, says nothing
/// more. Neither is written once the lock is free, then or later.
#[test]
fn a_write_blocked_on_the_lock_at_quit_gives_up_and_writes_nothing_later() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    let in_flight = scene.line("in-flight");
    let _behind = scene.line("behind");
    let blocked = run_later(in_flight);

    let said = quit_within_limit(&mut scene);

    // Freed after the limit: the write still waiting must not land now.
    drop(held);
    let said = said.expect("the quit ended within its limit");
    let drained = blocked.join().expect("the write in flight ended");
    assert_eq!(not_written(&said, &scene.old), 2, "{said:?}");
    assert!(
        !said.iter().any(|line| line.contains("still running")),
        "{said:?}"
    );
    let drained = drained_failures(&drained);
    assert!(drained.is_empty(), "{drained:?}");
    assert!(commands_in(&scene.old, &["in-flight", "behind"]).is_empty());
}

/// A lock held only briefly: the quit's lines wait for it and are written,
/// in order, and nothing is said.
#[test]
fn a_lock_held_briefly_at_quit_lets_the_lines_be_written_in_order() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    let in_flight = scene.line("in-flight");
    let _behind = scene.line("behind");
    let later = run_later(in_flight);
    let released = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(held);
    });
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);

    let said = flush.run_within(NO_END);

    released.join().expect("released");
    deliver(&mut scene, later);
    assert!(said.is_empty(), "{said:?}");
    let all = ["before", "in-flight", "behind"];
    assert_eq!(commands_in(&scene.old, &all), all);
}

/// A project's close with the lock held elsewhere ends at its limit too,
/// and says its line as not written.
#[test]
fn a_close_with_the_journal_locked_elsewhere_ends_at_its_limit() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    scene.held(scene.project, "taken");
    let project = scene.project;
    let mut taken = scene.app.agent.journal.take_project(project);
    taken.extend(scene.app.agent.admission_journal.take_project(project));
    let flush = (scene.app.agent.journal)
        .close_flush(project, taken)
        .expect("a line to write");
    let (ended, said) = mpsc::channel();
    std::thread::spawn(move || ended.send(flush.run_within(LIMIT)).ok());

    let said = said.recv_timeout(NO_END).ok();

    drop(held);
    let said = said.expect("the close ended within its limit");
    assert_eq!(not_written(&said, &scene.old), 1, "{said:?}");
    assert!(commands_in(&scene.old, &["taken"]).is_empty());
}

/// A close with a write in flight blocked on the lock and a line behind
/// it: the write gives up while the close still waits, so each line is
/// said once in all as not written, and no write as still running.
#[test]
fn a_write_blocked_on_the_lock_at_close_is_said_once_as_not_written() {
    let mut scene = scene();
    let held = lock_held_elsewhere(&scene.old);
    let in_flight = scene.line("in-flight");
    scene.held(scene.project, "behind");
    let blocked = run_later(in_flight);
    let project = scene.project;
    let mut taken = scene.app.agent.journal.take_project(project);
    taken.extend(scene.app.agent.admission_journal.take_project(project));
    let flush = (scene.app.agent.journal)
        .close_flush(project, taken)
        .expect("a line to write");
    let (ended, said) = mpsc::channel();
    std::thread::spawn(move || ended.send(flush.run_within(LIMIT)).ok());

    let said = said.recv_timeout(NO_END).ok();

    drop(held);
    let said = said.expect("the close ended within its limit");
    let drained = blocked.join().expect("the write in flight ended");
    let mut all = drained_failures(&drained);
    all.extend(said);
    assert_eq!(not_written(&all, &scene.old), 2, "{all:?}");
    assert!(
        !all.iter().any(|line| line.contains("still running")),
        "{all:?}"
    );
    assert!(commands_in(&scene.old, &["in-flight", "behind"]).is_empty());
}
