//! A run's outputs are of one state of its project (#4445): a branch switch
//! between the reading of the project and the first file starts the run again
//! from nothing, within the one time limit, or stops it with nothing written.

use std::path::Path;
use std::time::Duration;

use iced::Task;
use signex_types::output_job::{JobOutput, OutputJob, OutputKind, RunTrigger};

use super::pipeline::StartRun;
use super::pipeline_tests::{tree, write_job};
use super::run::RunAsk;
use super::tests::project_app;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::{open_with, sheet_with_net};
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::{Message, Signex};

/// A BOM and a netlist into `out`.
fn job() -> OutputJob {
    OutputJob {
        outputs: vec![
            JobOutput::new("BOM", OutputKind::Bom),
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        ..OutputJob::default()
    }
}

/// Start the job in `dir` as the window does; its first step has not run.
fn start(app: &mut Signex, dir: &Path) -> Task<Message> {
    let job_path = write_job(dir, &job());
    app.start_job_run(StartRun {
        job_path,
        job: job(),
        ask: RunAsk::default(),
        asked_by: app.window_subject(),
        trigger: RunTrigger::Manual,
        waiting: None,
    })
}

/// Switch to a branch whose sheet has R2 in place of R1, the reload of the
/// open sheet included.
fn switch(app: &mut Signex, dir: &Path) {
    app.document_state.begin_branch_switch(dir.to_path_buf());
    app.begin_checkout("other".to_string());
    let done = SwitchDone {
        root: dir.to_path_buf(),
        branch: "other".to_string(),
        changed: Vec::new(),
        reopen: Vec::new(),
        projects: Vec::new(),
    };
    let landed = app.update(
        ProjectGitMsg::BranchSwitched {
            project_id: app.document_state.projects[0].id,
            result: Ok(done),
        }
        .into(),
    );
    settle(app, landed);
    let sheet = dir.join("main.snxsch");
    let other = sheet_with_net("R2", "NET_B", &[]);
    open_with(&mut app.document_state, &sheet, other);
}

/// The texts of all files the job wrote.
fn written(dir: &Path) -> Vec<String> {
    let files = tree(&dir.join("out")).into_values();
    files
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect()
}

#[test]
fn a_switch_before_the_first_file_starts_the_run_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let first_step = start(&mut app, dir.path());
    switch(&mut app, dir.path());

    settle(&mut app, first_step);

    let files = written(dir.path());
    assert_eq!(files.len(), 2, "one package: {files:?}");
    for text in files {
        assert!(text.contains("R2"), "of the new branch: {text}");
        assert!(!text.contains("R1"), "none of the branch left: {text}");
    }
}

#[test]
fn a_switch_before_the_first_file_with_no_time_left_writes_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    app.agent.read_wait = Duration::ZERO;
    let first_step = start(&mut app, dir.path());
    switch(&mut app, dir.path());

    settle(&mut app, first_step);

    assert!(!dir.path().join("out").exists(), "nothing written");
    let job = dir.path().join("fab.snxout");
    assert!(app.output_jobs().runs.running(&job).is_none(), "it ended");
    let project = app.document_state.projects[0].path.display().to_string();
    let entries = crate::diagnostics::recent_entries();
    let is_said = |text: &str| text.contains("Nothing was written") && text.contains(&project);
    assert!(entries.iter().any(|entry| is_said(&entry.message)));
}

/// With no time to wait, a run that waited or started again would stop.
#[test]
fn with_no_switch_a_run_goes_through() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    app.agent.read_wait = Duration::ZERO;

    let first_step = start(&mut app, dir.path());
    settle(&mut app, first_step);

    let files = written(dir.path());
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().all(|text| text.contains("R1")), "{files:?}");
}
