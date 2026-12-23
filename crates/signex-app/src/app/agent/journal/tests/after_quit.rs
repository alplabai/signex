//! #4229: a line queued after the quit took the lines (while the quit's
//! chain waits to run) is written after them, in order, or said as not
//! written; never lost without a word, never written ahead of them.

use std::time::Duration;

use super::super::queue::QuitFlush;
use super::rebind::{Scene, scene};
use super::rename_wait::{commands_in, deliver, run_later};
use crate::app::handlers::menu::export::settle;

/// Long enough for every write here; no test waits for it to pass.
const LIMIT: Duration = Duration::from_secs(5);

/// What the quit takes, from both queues, as `flush_quit_writes_then` does.
fn quit_takes(scene: &mut Scene) -> QuitFlush {
    let admission = scene.app.agent.admission_journal.take_for_quit();
    scene.app.agent.journal.take_for_quit().and(admission)
}

/// A line queued after the take, whose own task never runs (the app exits
/// first): the quit's flush writes it, after what it took.
#[test]
fn a_line_queued_after_the_take_is_written_by_the_quit_after_its_lines() {
    let mut scene = scene();
    scene.held(scene.project, "taken");
    let flush = quit_takes(&mut scene);
    let _never_run = scene.line("late");

    let said = flush.run_within(LIMIT);

    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        commands_in(&scene.old, &["taken", "late"]),
        ["taken", "late"]
    );
}

/// A line queued after the take whose task runs before the quit's flush:
/// it does not land ahead of the lines the quit took.
#[test]
fn a_line_queued_after_the_take_does_not_land_before_the_taken_lines() {
    let mut scene = scene();
    scene.held(scene.project, "taken");
    let flush = quit_takes(&mut scene);
    let late = scene.line("late");
    deliver(&mut scene, run_later(late));

    let said = flush.run_within(LIMIT);

    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        commands_in(&scene.old, &["taken", "late"]),
        ["taken", "late"]
    );
}

/// The quit's chain built with nothing to write, then a line queued before
/// the chain runs: the chain writes it before what comes after the quit.
#[test]
fn a_quit_with_nothing_taken_still_writes_a_line_queued_before_it_runs() {
    let mut scene = scene();
    let quit = scene.app.flush_quit_writes_then(iced::Task::none());
    let _never_run = scene.line("late");

    settle(&mut scene.app, quit);

    assert_eq!(commands_in(&scene.old, &["late"]), ["late"]);
}

/// A line queued once the quit's flush has ended is not written, and is
/// said as not written.
#[test]
fn a_line_queued_after_the_quit_flush_ended_is_said_as_not_written() {
    let mut scene = scene();
    let flush = quit_takes(&mut scene);
    assert!(flush.run_within(LIMIT).is_empty());
    let journal = scene.old.join(".signex").join("agent-edits.jsonl");
    let needle = format!("a line for {} was not written", journal.display());
    let before = crate::diagnostics::logged_count(&needle);

    let late = scene.line("late");
    deliver(&mut scene, run_later(late));

    assert_eq!(crate::diagnostics::logged_count(&needle) - before, 1);
    assert!(commands_in(&scene.old, &["late"]).is_empty());
}
