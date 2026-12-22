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

use super::rebind::{Scene, edits_in, scene, unbound_scene};
use crate::app::Message;
use crate::app::handlers::menu::export::settle;

/// How long the write in flight is held back before it runs: long enough
/// that a move not waiting for it would run first.
const WRITE_DELAY: Duration = Duration::from_millis(200);

fn said_anywhere(scene: &Scene) -> usize {
    scene.said_for_old() + scene.said_for_new()
}

/// The command of each line in the edit journal of `dir`, in file order,
/// by which of `commands` it names.
fn commands_in<'a>(dir: &Path, commands: &[&'a str]) -> Vec<&'a str> {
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
fn run_later(task: Task<Message>) -> JoinHandle<Vec<Message>> {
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
fn deliver(scene: &mut Scene, later: JoinHandle<Vec<Message>>) {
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
    let in_flight = scene.line("in-flight");
    let rename = scene.submit();
    let after = scene.line("after");

    settle(&mut scene.app, Task::batch([rename, after]));

    assert!(scene.old.exists() && !scene.new.exists(), "nothing moved");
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

#[test]
fn a_close_mid_rename_says_each_waiting_line_once_and_holds_nothing() {
    let mut scene = scene();
    let said = said_anywhere(&scene);
    let rename = scene.submit();
    let during = scene.line("during");
    settle(&mut scene.app, during);

    let close = (scene.app.release_project_root(scene.project)).expect("a bound root");
    settle(&mut scene.app, close);
    settle(&mut scene.app, rename);

    assert_eq!(said_anywhere(&scene) - said, 1);
    assert!(commands_in(&scene.new, &["during"]).is_empty());
    assert!(commands_in(&scene.old, &["during"]).is_empty());
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal_binds_running.is_empty());
    assert!(scene.app.agent.journal.take_for_quit().is_idle());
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
