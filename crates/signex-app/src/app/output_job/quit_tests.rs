//! A quit while an Export Job writes its package waits for all of it: the
//! files, the list of written files and Clear. A package that fails holds
//! nothing.

use std::path::Path;

use iced::Task;
use signex_types::output_job::{JobOutput, JobProfile, OutputJob, OutputKind};

use super::JobTabMsg;
use super::pipeline::RunStage;
use super::pipeline_tests::write_job;
use super::tests::{headless, project_app};
use crate::app::{Message, Signex, WindowMsg};
use crate::task_driver::TaskDriver;

const BOM: &str = "ProjectA-bom.csv";
const NETLIST: &str = "ProjectA.NET";

/// `outputs` into `out`, which Clear empties of earlier runs.
fn clearing_job(outputs: &[&str]) -> OutputJob {
    let outputs = outputs.iter().map(|name| name.to_string()).collect();
    let mut release = JobProfile::new("Release", outputs);
    release.validate = false;
    release.folder = Some("out".into());
    release.clear_folder = true;
    OutputJob {
        default_profile: Some("Release".into()),
        outputs: vec![
            JobOutput::new("BOM", OutputKind::Bom),
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        profiles: vec![release],
        ..OutputJob::default()
    }
}

/// Run what `task` does now and take its messages through `update` once.
fn step(driver: &mut TaskDriver, app: &mut Signex, task: Task<Message>) -> Task<Message> {
    let messages = driver.outputs(task).expect("the step ran");
    Task::batch(messages.into_iter().map(|message| app.update(message)))
}

/// Press Run on the tab of `job` and stop as its package starts: the
/// package's first step, not run yet. A headless command would run it whole.
fn run_until_package(driver: &mut TaskDriver, app: &mut Signex, job: &Path) -> Task<Message> {
    let open = app.open_output_job_tab(job.to_path_buf());
    driver.settle(app, open).expect("the tab opened");
    let mut task = app.update(Message::from(JobTabMsg::RunPressed {
        job: job.to_path_buf(),
        selected: false,
    }));
    for _ in 0..50 {
        let run = app.output_jobs().runs.latest(job);
        if run.is_some_and(|run| run.stage == RunStage::Packaging) {
            return task;
        }
        task = step(driver, app, task);
    }
    let run = app.output_jobs().runs.latest(job);
    let ended = run.map(|run| (run.stage, run.stopped.clone()));
    panic!("the run did not come to its package: {ended:?}");
}

/// Quit as the package of `job` starts; the app has exited afterwards.
fn quit_during_the_package(app: &mut Signex, job: &Path) {
    let mut driver = TaskDriver::new();
    let package = run_until_package(&mut driver, app, job);
    app.ui_state.main_window_opened = true;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());

    let quit = app.update(Message::Window(WindowMsg::QuitRequested));
    let quit = step(&mut driver, app, quit);
    assert!(!driver.has_exited(), "the quit did not wait");
    assert!(app.ui_state.running_exports.is_quit_waiting());
    driver
        .settle(app, Task::batch([package, quit]))
        .expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
}

fn run_whole(app: &mut Signex, dir: &Path, outputs: &[&str]) {
    let job = write_job(dir, &clearing_job(outputs));
    headless(app, "run_output_job", &[&format!("path={}", job.display())]);
}

#[test]
fn a_quit_during_a_package_leaves_the_package_the_list_and_the_clear_done() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let mut app = project_app(dir.path());
    run_whole(&mut app, dir.path(), &["Netlist"]);
    assert!(out.join(NETLIST).is_file(), "an earlier run wrote it");
    let job = write_job(dir.path(), &clearing_job(&["BOM"]));

    quit_during_the_package(&mut app, &job);

    assert!(out.join(BOM).is_file(), "the package was written");
    assert!(!out.join(NETLIST).exists(), "Clear ran");
    // Clear deletes only listed files, so the list names the BOM.
    drop(app);
    let mut next = project_app(dir.path());
    run_whole(&mut next, dir.path(), &["Netlist"]);
    assert!(!out.join(BOM).exists(), "the list was kept");
}

#[test]
fn a_package_that_fails_does_not_hold_the_quit() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &clearing_job(&["BOM"]));
    std::fs::write(dir.path().join("out"), b"in the way").expect("a file");

    quit_during_the_package(&mut app, &job);

    let run = app.output_jobs().runs.latest(&job).expect("the run");
    assert!(run.stopped.is_some(), "it could not write");
}
