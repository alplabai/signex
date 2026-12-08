//! #3080: a compile stopped at its limit leaves its thread running, since
//! Typst cannot be interrupted. Until that thread ends the tab starts no
//! other compile: an edit meanwhile is owed, as while a compile runs, so
//! edits do not pile up spinning threads.

use std::sync::Arc;

use iced::Task;
use signex_notebook::OverdueCompile;

use super::NotebookMsg;
use super::compile::CompileOutcome;
use super::edit::typed;
use super::tests::{NOTEBOOK, app_with_notebook};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

fn edit(app: &mut Signex, id: ProjectId, c: char) -> Task<Message> {
    app.update(Message::from(NotebookMsg::TextActed {
        project_id: id,
        action: typed(c),
    }))
}

/// Edit the tab and land its compile as stopped at its limit, its thread
/// `overdue`: the compile's generation and the task the landing returned.
fn land_stopped(app: &mut Signex, id: ProjectId, overdue: OverdueCompile) -> (u64, Task<Message>) {
    let _compiling = edit(app, id, 'x');
    let generation = app.ui_state.notebook_tabs[&id]
        .compile
        .running
        .expect("a compile runs");
    let mut stopped = CompileOutcome::failed_to_run("stopped at its limit".into(), generation);
    stopped.overdue = Some(overdue);
    let landed = app.update(Message::from(NotebookMsg::Compiled {
        project_id: id,
        outcome: Arc::new(stopped),
    }));
    (generation, landed)
}

#[test]
fn no_compile_starts_while_a_stopped_compiles_thread_still_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let (overdue, thread_end) = OverdueCompile::watch();
    let (_generation, _landed) = land_stopped(&mut app, id, overdue);
    assert!(app.ui_state.notebook_tabs[&id].compile.running.is_none());
    let _edited = edit(&mut app, id, 'y');
    let compile = &app.ui_state.notebook_tabs[&id].compile;
    assert!(
        compile.running.is_none(),
        "no second compile beside the stopped one's thread"
    );
    assert!(compile.owed, "the edit's compile is owed");
    drop(thread_end);
}

#[test]
fn the_owed_compile_runs_when_the_stopped_compiles_thread_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let (overdue, thread_end) = OverdueCompile::watch();
    let (generation, landed) = land_stopped(&mut app, id, overdue);
    let _edited = edit(&mut app, id, 'y');
    assert!(app.ui_state.notebook_tabs[&id].compile.owed);
    drop(thread_end);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, landed)
        .expect("the task settles");
    let compile = &app.ui_state.notebook_tabs[&id].compile;
    assert!(compile.running.is_none(), "the owed compile ran and landed");
    assert!(!compile.owed);
    assert!(compile.overdue.is_none(), "the ended thread is let go");
    assert!(
        (compile.last.as_ref()).is_some_and(|last| last.generation > generation),
        "the newest compile is of the edit"
    );
}

/// Waiting for a stopped compile's thread holds no runtime thread: the
/// task driver (a headless run's runtime, as quitting drops the app's)
/// drops at once while that thread still runs, here for good.
#[test]
fn waiting_for_a_stopped_compiles_thread_does_not_hold_the_runtime() {
    use crate::task_driver::{DriverLimits, TaskDriver};
    let (overdue, thread_end) = OverdueCompile::watch();
    let (dropped, driver_gone) = std::sync::mpsc::channel();
    // ast-grep-ignore: no-raw-spawn (test only: the driver runs on its own thread, so a held runtime fails the test instead of hanging it)
    std::thread::spawn(move || {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
        let (_generation, landed) = land_stopped(&mut app, id, overdue);
        let mut driver = TaskDriver::with_limits(DriverLimits {
            max_duration: std::time::Duration::from_secs(1),
            ..DriverLimits::default()
        });
        let _timed_out = driver.settle(&mut app, landed);
        drop(driver);
        let _gone = dropped.send(());
    });
    let gone = driver_gone.recv_timeout(std::time::Duration::from_secs(20));
    drop(thread_end);
    assert!(
        gone.is_ok(),
        "the runtime drops while the stopped compile's thread runs"
    );
}

#[test]
fn a_stopped_compile_whose_thread_ended_does_not_hold_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let (overdue, thread_end) = OverdueCompile::watch();
    drop(thread_end);
    let (generation, _landed) = land_stopped(&mut app, id, overdue);
    let _edited = edit(&mut app, id, 'y');
    let compile = &app.ui_state.notebook_tabs[&id].compile;
    assert!(
        compile.running.is_some_and(|next| next > generation),
        "the next edit compiles"
    );
}
