//! A folder rename and its project's journal (IO grant series S4), from
//! Rename Project's submit: the project's lines wait until the rename
//! ends, and its writes in flight end before anything moves; a rename
//! whose writes do not end in time is refused and moves nothing. Every
//! line is then written once, in order, where the project is.

use std::path::Path;
use std::thread::JoinHandle;
use std::time::Duration;

use futures::StreamExt as _;
use iced::Task;

use signex_io::{EffectScope, Failure, JournalAppend, JournalOutcome, JournalSink, NotAppended};

use super::super::Journal;
use super::super::said::UNCONFIRMED;
use super::super::tests_support::{another_bound_project, bind, loaded, queue_line_for};
use super::rebind::{Scene, edit_line, edits_in, scene, scene_with, unbound_scene};
use crate::app::Message;
use crate::app::handlers::menu::export::settle;
use crate::configure::native::native_ports;

/// How long the write in flight is held back before it runs: long enough
/// that a move not waiting for it would run first.
const WRITE_DELAY: Duration = Duration::from_millis(200);

fn said_anywhere(scene: &Scene) -> usize {
    scene.said_for_old() + scene.said_for_new()
}

/// How often Messages said a line of the edit journal in either folder
/// could not be confirmed.
fn unconfirmed_anywhere(scene: &Scene) -> usize {
    [&scene.old, &scene.new]
        .into_iter()
        .map(|dir| {
            let path = dir.join(".signex").join(Journal::Edits.file_name());
            crate::diagnostics::logged_count(&format!("{UNCONFIRMED} for {}", path.display()))
        })
        .sum()
}

/// A journal sink that answers the append of the line whose command is
/// `unknown` with an outcome not known (its answer lost, or unconfirmed)
/// and writes it nowhere; every other append goes to `inner`.
struct UnknownOutcome {
    inner: Box<dyn JournalSink>,
    lost: bool,
}

impl JournalSink for UnknownOutcome {
    fn append(
        &self,
        scope: &EffectScope,
        append: JournalAppend,
        reply: signex_io::Reply<JournalOutcome>,
    ) {
        if !append.line.contains("\"command\":\"unknown\"") {
            return self.inner.append(scope, append, reply);
        }
        if !self.lost {
            reply.send(Err(NotAppended::Unconfirmed(Failure::Io("gone".into()))));
        }
        // A reply dropped unanswered is a lost answer.
    }
}

/// The files of the recovery folder and when each was last changed.
fn recovery_files(scene: &Scene) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
    let Some(dir) = scene.app.document_state.autosave.dir() else {
        return Vec::new();
    };
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.modified().ok()?)))
        .collect();
    files.sort();
    files
}

/// The command of each line in the edit journal of `dir`, in file order,
/// by which of `commands` it names.
pub(super) fn commands_in<'a>(dir: &Path, commands: &[&'a str]) -> Vec<&'a str> {
    (edits_in(dir).iter())
        .filter_map(|line| {
            (commands.iter())
                .find(|command| line.contains(&format!("\"command\":\"{command}\"")))
                .copied()
        })
        .collect()
}

/// Run `task` (a journal write already started) on a thread of its own
/// after [`WRITE_DELAY`], and hand back the messages it produced.
pub(super) fn run_later(task: Task<Message>) -> JoinHandle<Vec<Message>> {
    std::thread::spawn(move || {
        std::thread::sleep(WRITE_DELAY);
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            return Vec::new();
        };
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let actions: Vec<_> = runtime.block_on(stream.collect());
        (actions.into_iter())
            .filter_map(|action| match action {
                iced_runtime::Action::Output(message) => Some(message),
                _ => None,
            })
            .collect()
    })
}

/// Hand the messages of the write run by [`run_later`] to the app, then
/// run what waited behind it.
pub(super) fn deliver(scene: &mut Scene, later: JoinHandle<Vec<Message>>) {
    for message in later.join().expect("the write ran") {
        let task = scene.app.update(message);
        settle(&mut scene.app, task);
    }
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);
}

#[test]
fn a_line_in_flight_when_the_rename_begins_is_written_once_before_the_move() {
    let mut scene = scene();
    let said = said_anywhere(&scene);
    let in_flight = scene.line("in-flight");
    let later = run_later(in_flight);
    let rename = scene.submit();
    let after = scene.line("after");

    settle(&mut scene.app, Task::batch([rename, after]));
    deliver(&mut scene, later);

    assert!(!scene.old.exists(), "the folder moved");
    let all = ["before", "in-flight", "after"];
    assert_eq!(commands_in(&scene.new, &all), all);
    assert_eq!(said_anywhere(&scene), said, "nothing was said unwritten");
}

#[test]
fn a_line_made_while_the_folder_moves_waits_and_is_written_once_in_order() {
    let mut scene = scene();
    let project = scene.project;
    scene.held(project, "queued");
    let rename = scene.submit();
    let during = scene.line("during");
    assert!(scene.app.agent.journal_waiting.contains_key(&project));

    settle(&mut scene.app, Task::batch([rename, during]));
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);

    let all = ["before", "queued", "during"];
    assert_eq!(commands_in(&scene.new, &all), all);
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
}

#[test]
fn a_rename_whose_journal_write_does_not_end_in_time_moves_nothing() {
    let mut scene = scene();
    scene.app.agent.rename_journal_wait = Duration::from_millis(50);
    let said = said_anywhere(&scene);
    let recovery = recovery_files(&scene);
    let in_flight = scene.line("in-flight");
    let rename = scene.submit();
    let after = scene.line("after");

    settle(&mut scene.app, Task::batch([rename, after]));

    assert!(scene.old.exists() && !scene.new.exists(), "nothing moved");
    assert!(
        scene.old.join("Foo.snxprj").exists(),
        "the file keeps its name"
    );
    assert!(!scene.old.join("Bar.snxprj").exists());
    assert_eq!(recovery_files(&scene), recovery, "no recovery copy touched");
    let error = (scene.app.ui_state.rename_dialog.as_ref()).and_then(|dialog| dialog.error.clone());
    assert_eq!(
        error.as_deref(),
        Some("An agent journal write is still running. Rename the project once it has finished.")
    );
    settle(&mut scene.app, in_flight);
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);
    let all = ["before", "in-flight", "after"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert_eq!(said_anywhere(&scene), said, "nothing was said unwritten");
}

/// Hakan, 2026-12-22: a write whose outcome is not known is never
/// repeated. Its answer lost or unconfirmed while the folder is renamed,
/// it is said once as could not be confirmed and written in neither
/// folder; the rename and the line after it go on.
#[test]
fn a_write_whose_outcome_is_unknown_around_a_rename_is_said_once_and_never_repeated() {
    for lost in [true, false] {
        let ports =
            native_ports().wrap_journal_sink(|inner| Box::new(UnknownOutcome { inner, lost }));
        let mut scene = scene_with(ports);
        let said = said_anywhere(&scene);
        let in_flight = scene.line("unknown");
        let later = run_later(in_flight);
        let rename = scene.submit();
        let after = scene.line("after");

        settle(&mut scene.app, Task::batch([rename, after]));
        deliver(&mut scene, later);

        assert!(!scene.old.exists(), "the folder moved (lost: {lost})");
        let all = ["before", "unknown", "after"];
        assert_eq!(commands_in(&scene.new, &all), ["before", "after"]);
        assert_eq!(unconfirmed_anywhere(&scene), 1, "lost: {lost}");
        assert_eq!(said_anywhere(&scene) - said, 1, "lost: {lost}");
    }
}

/// Only the renamed project's writes are waited for: another project's
/// write held in flight neither delays nor refuses the rename.
#[test]
fn another_projects_write_in_flight_does_not_hold_the_rename() {
    let mut scene = scene();
    let other_dir = scene.old.parent().expect("a base").join("Other");
    std::fs::create_dir(&other_dir).unwrap();
    let other = another_bound_project(&mut scene.app, &other_dir.join("Other.snxprj"));
    let held = queue_line_for(&mut scene.app, other, Journal::Edits, edit_line("other"));
    let started = std::time::Instant::now();

    let rename = scene.submit();
    settle(&mut scene.app, rename);

    assert!(
        !scene.old.exists() && scene.new.exists(),
        "the folder moved"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    settle(&mut scene.app, held);
    assert_eq!(commands_in(&other_dir, &["other"]), ["other"]);
}

/// The rename's wait counts its own project only: a project sharing the
/// folder (whose rename then keeps the folder, so nothing moves) has its
/// write in flight, and the renamed project's mark is already met.
#[test]
fn the_wait_of_a_rename_does_not_count_a_write_of_a_project_sharing_its_folder() {
    let mut scene = scene();
    let shared = another_bound_project(&mut scene.app, &scene.old.join("Shared.snxprj"));
    let held = queue_line_for(&mut scene.app, shared, Journal::Edits, edit_line("shared"));

    let mark = scene.app.journal_rename_started(scene.project);

    assert!(mark.wait(Duration::ZERO), "only the renamed project counts");
    settle(&mut scene.app, held);
}

#[test]
fn a_failed_move_writes_the_waiting_lines_once_in_the_old_folder() {
    let mut scene = scene();
    let project = scene.project;
    // The new name is taken: the worker refuses before anything moves.
    std::fs::create_dir(&scene.new).unwrap();
    scene.held(project, "queued");
    let rename = scene.submit();
    let during = scene.line("during");

    settle(&mut scene.app, Task::batch([rename, during]));
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);

    let all = ["before", "queued", "during"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert!(!scene.new.join(".signex").exists());
    assert!(scene.app.agent.journal_waiting.is_empty());
}

#[test]
fn a_rebind_not_issued_after_the_move_says_each_waiting_line_and_holds_nothing() {
    let mut scene = scene();
    let said = said_anywhere(&scene);
    let rename = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    let person = scene.app.configured_person.clone();
    scene.app.configured_person = signex_io::ActorId::opaque("not-a-member").expect("an id");

    settle(&mut scene.app, rename);
    scene.app.configured_person = person;

    assert!(!scene.old.exists(), "the folder moved");
    assert_eq!(said_anywhere(&scene) - said, 1);
    assert!(commands_in(&scene.new, &["during"]).is_empty());
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
}

#[test]
fn a_first_bind_landing_mid_rename_stamps_nothing_until_the_rename_ends() {
    let mut scene = unbound_scene();
    let bind = scene.app.bind_project_root(scene.project, &scene.old);
    let waited = scene.line("waited");
    settle(&mut scene.app, waited);
    let rename = scene.submit();

    settle(&mut scene.app, bind);

    assert!(
        scene.app.agent.journal_waiting.contains_key(&scene.project),
        "the line still waits"
    );
    assert!(edits_in(&scene.old).is_empty());
    settle(&mut scene.app, rename);
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);
    assert_eq!(commands_in(&scene.new, &["waited"]), ["waited"]);
    assert!(scene.app.agent.journal_waiting.is_empty());
}

/// The person closes the project: it leaves the list, then its root is
/// released, as Close Project does. The task that writes its lines and
/// releases the root.
pub(super) fn close(scene: &mut Scene) -> Task<Message> {
    let project = scene.project;
    (scene.app.document_state.projects).retain(|open| open.id != project);
    (scene.app.release_project_root(project)).expect("a bound root")
}

/// A close during the rename whose flush runs before the move: the line
/// made before the rename and the one made during it are written once, in
/// order, in the old folder.
#[test]
fn a_close_mid_rename_before_the_move_writes_the_lines_once_in_order() {
    let mut scene = scene();
    let project = scene.project;
    let said = said_anywhere(&scene);
    scene.held(project, "queued");
    let rename = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    let all = ["before", "queued", "during"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert_eq!(said_anywhere(&scene), said, "nothing was said unwritten");
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal_binds_running.is_empty());
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
    settle(&mut scene.app, rename);
}

/// A close during the rename whose flush runs after the move: the lines
/// stamped for the old folder are refused by the store, each said once,
/// and written nowhere.
#[test]
fn a_close_mid_rename_after_the_move_says_each_line_once() {
    let mut scene = scene();
    let project = scene.project;
    let said = said_anywhere(&scene);
    scene.held(project, "queued");
    let _rename_not_answered = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    // The move the rename's worker makes, its answer not in yet.
    std::fs::rename(&scene.old, &scene.new).unwrap();

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    let all = ["before", "queued", "during"];
    assert_eq!(commands_in(&scene.new, &all), ["before"]);
    assert_eq!(said_anywhere(&scene) - said, 2);
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal.take_for_quit().is_idle());

    // Opened and bound again in the new folder, a new instance: its line
    // is written there; the refused lines are not tried again or said again.
    let reopened = loaded(&mut scene.app, &scene.new.join("Foo.snxprj"));
    bind(&mut scene.app, reopened, &scene.new);
    let line = queue_line_for(
        &mut scene.app,
        reopened,
        Journal::Edits,
        edit_line("reopened"),
    );
    settle(&mut scene.app, line);

    let all = ["before", "queued", "during", "reopened"];
    assert_eq!(commands_in(&scene.new, &all), ["before", "reopened"]);
    assert_eq!(said_anywhere(&scene) - said, 2, "not said a second time");
}

/// A close during the rename does not end the rename's wait for a write
/// in flight early: the move waits for that write, which lands once.
#[test]
fn a_close_mid_rename_does_not_end_the_wait_for_a_write_in_flight() {
    let mut scene = scene();
    let in_flight = scene.line("in-flight");
    let later = run_later(in_flight);
    let rename = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    let closed = close(&mut scene);

    settle(&mut scene.app, rename);
    deliver(&mut scene, later);
    settle(&mut scene.app, closed);

    let all = ["before", "in-flight", "during"];
    assert_eq!(commands_in(&scene.new, &all), ["before", "in-flight"]);
}

/// The quit begins while a write is stuck and a rename waits for it; the
/// rename is refused and its waiting line queued behind the stuck write.
/// The quit's flush waits for that line too, so it is written, not lost.
#[test]
fn a_quit_after_a_refused_rename_writes_the_line_queued_behind_a_stuck_write() {
    let mut scene = scene();
    scene.app.agent.rename_journal_wait = Duration::from_millis(50);
    let stuck = scene.line("stuck");
    let rename = scene.submit();
    let after = scene.line("after");
    settle(&mut scene.app, after);
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let folder = scene.old.clone();
    let quit = std::thread::spawn(move || {
        let failures = flush.run();
        (failures, commands_in(&folder, &["after"]).len())
    });

    settle(&mut scene.app, rename);
    let later = run_later(stuck);
    // The stuck write's answer reaches the app only after it ends.
    std::thread::sleep(WRITE_DELAY * 2);
    deliver(&mut scene, later);
    let (failures, at_quit) = quit.join().expect("the flush ran");

    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(at_quit, 1, "the line is written before the quit goes on");
}

/// A rename refused while a write is stuck: its line "after" is queued
/// behind that write, which holds the quit for it. The stuck write's task,
/// not run yet.
fn behind_a_stuck_write() -> (Scene, Task<Message>) {
    let mut scene = scene();
    scene.app.agent.rename_journal_wait = Duration::from_millis(50);
    let stuck = scene.line("stuck");
    let rename = scene.submit();
    let after = scene.line("after");
    settle(&mut scene.app, after);
    settle(&mut scene.app, rename);
    assert!(!scene.new.exists(), "the rename was refused");
    (scene, stuck)
}

/// The hold for lines behind a stuck write ends when the quit takes them:
/// the quit's flush does not wait its full time for it.
#[test]
fn the_quit_taking_lines_behind_a_stuck_write_releases_their_hold() {
    let (mut scene, stuck) = behind_a_stuck_write();
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let later = run_later(stuck);
    let started = std::time::Instant::now();

    let failures = flush.run();

    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    deliver(&mut scene, later);
    assert_eq!(
        commands_in(&scene.old, &["stuck", "after"]),
        ["stuck", "after"]
    );
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
}

/// ... and when a close takes them.
#[test]
fn a_close_taking_lines_behind_a_stuck_write_releases_their_hold() {
    let (mut scene, stuck) = behind_a_stuck_write();
    let closed = close(&mut scene);
    let later = run_later(stuck);

    settle(&mut scene.app, closed);
    deliver(&mut scene, later);

    assert_eq!(
        commands_in(&scene.old, &["stuck", "after"]),
        ["stuck", "after"]
    );
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
}

/// ... and when a rename takes them back.
#[test]
fn a_rename_taking_back_lines_behind_a_stuck_write_releases_their_hold() {
    let (mut scene, stuck) = behind_a_stuck_write();
    scene.app.agent.rename_journal_wait = Duration::from_secs(5);
    let later = run_later(stuck);

    let rename = scene.submit();
    settle(&mut scene.app, rename);
    deliver(&mut scene, later);

    let all = ["before", "stuck", "after"];
    assert_eq!(commands_in(&scene.new, &all), all);
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
}

/// A project closed after the quit took its line queued behind a write in
/// flight: both flushes end once that write does, say nothing, and the
/// line is written once, before the close releases the folder.
#[test]
fn a_close_after_the_quit_took_its_line_ends_with_the_write_in_flight() {
    let mut scene = scene();
    let said = said_anywhere(&scene);
    let in_flight = scene.line("in-flight");
    let behind = scene.line("behind");
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let closed = close(&mut scene);
    let later = run_later(in_flight);
    let started = std::time::Instant::now();

    let quit = std::thread::spawn(move || flush.run());
    settle(&mut scene.app, Task::batch([closed, behind]));
    let failures = quit.join().expect("the quit's flush ran");
    deliver(&mut scene, later);

    assert!(failures.is_empty(), "{failures:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    let all = ["before", "in-flight", "behind"];
    assert_eq!(commands_in(&scene.old, &all), all);
    assert_eq!(said_anywhere(&scene), said, "nothing was said");
}

/// The quit took a line queued behind a write in flight; an admission line
/// of the same project is then written on its own queue. That later write
/// does not stand in for the one in flight: the taken line is written
/// after the write in flight, never before it.
#[test]
fn a_write_begun_after_the_quit_took_its_lines_does_not_end_its_wait() {
    let mut scene = scene();
    let in_flight = scene.line("in-flight");
    let behind = scene.line("behind");
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let later_line = edit_line("admitted");
    let admitted = queue_line_for(
        &mut scene.app,
        scene.project,
        Journal::Admission,
        later_line,
    );
    settle(&mut scene.app, Task::batch([behind, admitted]));

    let quit = std::thread::spawn(move || flush.run());
    let later = run_later(in_flight);
    let failures = quit.join().expect("the quit's flush ran");
    deliver(&mut scene, later);

    assert!(failures.is_empty(), "{failures:?}");
    let all = ["before", "in-flight", "behind"];
    assert_eq!(commands_in(&scene.old, &all), all);
}

/// One project's write is stuck at quit; another project's taken line is
/// written without waiting for it.
#[test]
fn a_stuck_write_of_one_project_does_not_hold_another_projects_lines_at_quit() {
    let mut scene = scene();
    let other_dir = scene.old.parent().expect("a base").join("Other");
    std::fs::create_dir(&other_dir).unwrap();
    let other = another_bound_project(&mut scene.app, &other_dir.join("Other.snxprj"));
    let stuck = scene.line("stuck");
    let _behind = scene.line("behind");
    scene.held(other, "other");
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);

    let quit = std::thread::spawn(move || flush.run());
    let started = std::time::Instant::now();
    while commands_in(&other_dir, &["other"]).is_empty()
        && started.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    let other_at = started.elapsed();
    let later = run_later(stuck);
    let failures = quit.join().expect("the quit's flush ran");
    deliver(&mut scene, later);

    assert!(other_at < Duration::from_secs(5), "{other_at:?}");
    assert!(failures.is_empty(), "{failures:?}");
    let all = ["before", "stuck", "behind"];
    assert_eq!(commands_in(&scene.old, &all), all);
}

#[test]
fn a_quit_mid_rename_writes_the_waiting_line_once_the_rename_ends() {
    let mut scene = scene();
    let rename = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let folder = scene.new.clone();

    let quit = std::thread::spawn(move || {
        let failures = flush.run();
        (failures, edits_in(&folder).len())
    });
    settle(&mut scene.app, rename);
    let (failures, at_quit) = quit.join().expect("the flush ran");

    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(at_quit, 2);
    let all = ["before", "during"];
    assert_eq!(commands_in(&scene.new, &all), all);
}
