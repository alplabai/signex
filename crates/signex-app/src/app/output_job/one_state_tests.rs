//! A run's outputs are of one state of its project (#4445): when a sheet is
//! read again from disk between the reading of the project and the first
//! file, the run starts again from nothing, within the one time limit, or
//! stops with nothing written. The app itself switches no branch while a run
//! writes; another program can.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use signex_i18n::RenderTranslatable as _;
use signex_types::format::SnxSchematic;
use signex_types::output_job::{JobOutput, OutputJob, OutputKind, RunTrigger};

use super::pipeline::{JobFrom, StartRun};
use super::pipeline_tests::{tree, write_job};
use super::run::RunAsk;
use super::tests::project_app;
use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::app::{Message, Signex, TabKind};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

/// The project in `dir` with its sheet, which has R1, open in a tab.
pub(super) fn app_with_tab(dir: &Path) -> Signex {
    let mut app = project_app(dir);
    let sheet = dir.join("main.snxsch");
    let mut tab = crate::test_adapter::boardless_tab("main", sheet, TabKind::Schematic);
    tab.project_id = Some(app.document_state.projects[0].id);
    app.document_state.tabs.push(tab);
    app
}

/// A BOM and a netlist into `out`.
pub(super) fn job() -> OutputJob {
    OutputJob {
        outputs: vec![
            JobOutput::new("BOM", OutputKind::Bom),
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        ..OutputJob::default()
    }
}

/// Start the job in `dir` as the window does; its first step has not run.
pub(super) fn start(app: &mut Signex, dir: &Path) -> Task<Message> {
    let job_path = write_job(dir, &job());
    start_profile(app, job_path, None)
}

/// Start `profile` of the job at `job_path`, which was read just now.
pub(super) fn start_profile(
    app: &mut Signex,
    job_path: PathBuf,
    profile: Option<&str>,
) -> Task<Message> {
    let job = super::file::read_output_job(&job_path).expect("the job file");
    app.start_job_run(StartRun {
        from: JobFrom::file_now(app, &job_path),
        job_path,
        job,
        ask: RunAsk {
            profile: profile.map(str::to_string),
            ..RunAsk::default()
        },
        asked_by: app.window_subject(),
        trigger: RunTrigger::Manual,
        waiting: None,
    })
}

/// The file of the sheet has R2 in place of R1 now, and its read starts: the
/// task that lands it.
pub(super) fn begin_reload(app: &mut Signex, dir: &Path) -> Task<Message> {
    let sheet = dir.join("main.snxsch");
    let other = SnxSchematic::new(sheet_with_net("R2", "NET_B", &[]));
    let text = other.write_string().expect("encode");
    std::fs::write(&sheet, text).expect("write the sheet");
    app.start_disk_reload(sheet)
}

/// [`begin_reload`], landed.
pub(super) fn reload(app: &mut Signex, dir: &Path) {
    let read = begin_reload(app, dir);
    settle(app, read);
    let sheet = &app.document_state.engines[&dir.join("main.snxsch")];
    let part = &sheet.document().symbols[0].reference;
    assert_eq!(part, "R2", "fixture: the sheet was read again");
}

/// The texts of all files the job wrote.
pub(super) fn written(dir: &Path) -> Vec<String> {
    let files = tree(&dir.join("out")).into_values();
    files
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect()
}

#[test]
fn a_sheet_read_again_before_the_first_file_starts_the_run_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let first_step = start(&mut app, dir.path());
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    let files = written(dir.path());
    assert_eq!(files.len(), 2, "one package: {files:?}");
    for text in files {
        assert!(text.contains("R2"), "of the new branch: {text}");
        assert!(!text.contains("R1"), "none of the branch left: {text}");
    }
}

#[test]
fn a_sheet_read_again_with_no_time_left_writes_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    app.agent.read_wait = Duration::ZERO;
    let first_step = start(&mut app, dir.path());
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert!(!dir.path().join("out").exists(), "nothing written");
    let job = dir.path().join("fab.snxout");
    assert!(app.output_jobs().runs.running(&job).is_none(), "it ended");
    let project = app.document_state.projects[0].path.display().to_string();
    let entries = crate::diagnostics::recent_entries();
    let is_said = |text: &str| text.contains("Nothing was written") && text.contains(&project);
    assert!(entries.iter().any(|entry| is_said(&entry.message)));
}

/// `run_output_job` for an agent's headless run: its ticket, and the read of
/// the job file.
fn run_for_an_agent(app: &mut Signex, dir: &Path) -> (u64, Task<Message>) {
    let path = write_job(dir, &job());
    let command = AppCommandId::new("run_output_job").expect("a catalog id");
    let operand = format!("path={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands parse");
    let origin = Origin::agent(Some(4445));
    match app.with_origin(origin, |app| app.run_operands(&command, &args)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("the run did not wait for its job file: {outcome:?}"),
    }
}

/// The job file is read and the run started; what that left to do.
fn read_and_started(app: &mut Signex, dir: &Path, read: Task<Message>) -> Task<Message> {
    let messages = TaskDriver::new().outputs(read).expect("the job is read");
    let left: Vec<_> = messages.into_iter().map(|read| app.update(read)).collect();
    let job = dir.join("fab.snxout");
    assert!(app.output_jobs().runs.running(&job).is_some(), "it runs");
    Task::batch(left)
}

fn assert_turned_away(app: &Signex, dir: &Path, outcome: &CommandOutcome) {
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not turned away: {outcome:?}");
    };
    assert!(reason.render_en_us().contains("no-ceiling"), "{outcome:?}");
    assert!(!dir.join("out").exists(), "nothing written");
    let job = dir.join("fab.snxout");
    assert!(app.output_jobs().runs.running(&job).is_none(), "it ended");
}

/// What the caller may do can change between its request and the run (#3703).
#[test]
fn a_run_is_turned_away_when_its_caller_may_no_longer_start_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let (ticket, read) = run_for_an_agent(&mut app, dir.path());
    app.document_state.admission.forget_membership();

    let (outcome, _) = app.settle_deferred(ticket, read);

    assert_turned_away(&app, dir.path(), &outcome);
}

#[test]
fn a_run_is_turned_away_before_its_first_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let (ticket, read) = run_for_an_agent(&mut app, dir.path());
    let left = read_and_started(&mut app, dir.path(), read);
    app.document_state.admission.forget_membership();

    let (outcome, _) = app.settle_deferred(ticket, left);

    assert_turned_away(&app, dir.path(), &outcome);
}

#[test]
fn a_run_that_would_start_again_is_turned_away() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let (ticket, read) = run_for_an_agent(&mut app, dir.path());
    let left = read_and_started(&mut app, dir.path(), read);
    reload(&mut app, dir.path());
    app.document_state.admission.forget_membership();

    let (outcome, _) = app.settle_deferred(ticket, left);

    assert_turned_away(&app, dir.path(), &outcome);
}

#[test]
fn an_agents_run_goes_through_while_it_may_run_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let (ticket, read) = run_for_an_agent(&mut app, dir.path());

    let (outcome, _) = app.settle_deferred(ticket, read);

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(written(dir.path()).len(), 2);
}

/// With no time to wait, a run that waited or started again would stop.
#[test]
fn with_no_switch_a_run_goes_through() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    app.agent.read_wait = Duration::ZERO;

    let first_step = start(&mut app, dir.path());
    settle(&mut app, first_step);

    let files = written(dir.path());
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files.iter().all(|text| text.contains("R1")), "{files:?}");
}
