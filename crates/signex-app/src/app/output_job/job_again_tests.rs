//! The job file is an input of its run like the sheets (#4445): a run that
//! waited, or starts again, reads it again, so the sheets of one branch are
//! never written with the outputs and the folder of another. One that is
//! gone, or no longer has the profile, writes nothing and says why.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;
use signex_types::output_job::{
    BeforeClose, JobOutput, JobProfile, OutputJob, OutputKind, RunTrigger,
};

use super::one_state_tests::{
    app_with_tab, begin_reload, job, reload, start, start_profile, written,
};
use super::pipeline::{JobFrom, StartRun};
use super::pipeline_tests::{tree, write_job};
use super::run::RunAsk;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::project_git::{ProjectGitMsg, SwitchDone};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// The job as the other branch has it: a netlist alone, into `next`. Its
/// profile is `Auto`, as in [`auto_job`].
fn other_job() -> OutputJob {
    let mut auto = profile("Auto", "Netlist");
    auto.triggers.on_save = true;
    auto.triggers.before_close = BeforeClose::Always;
    OutputJob {
        folder: "next".to_string(),
        outputs: vec![JobOutput::new("Netlist", OutputKind::Netlist)],
        profiles: vec![auto],
        ..OutputJob::default()
    }
}

/// [`job`] with a profile of its BOM that `set` gives a trigger.
fn auto_job(set: impl FnOnce(&mut JobProfile)) -> OutputJob {
    let mut auto = profile("Auto", "BOM");
    set(&mut auto);
    OutputJob {
        profiles: vec![auto],
        ..job()
    }
}

fn profile(name: &str, output: &str) -> JobProfile {
    let mut profile = JobProfile::new(name, vec![output.to_string()]);
    profile.validate = false;
    profile.triggers.wait_seconds = 0;
    profile
}

/// A checkout over the project's folder starts.
fn begin_switch(app: &mut Signex, dir: &Path) {
    app.document_state.begin_branch_switch(dir.to_path_buf());
    app.begin_checkout("other".to_string());
}

/// The checkout wrote the other branch's job file and reports back.
fn land_switch(app: &mut Signex, dir: &Path) -> Task<Message> {
    write_job(dir, &other_job());
    let done = SwitchDone {
        root: dir.to_path_buf(),
        branch: "other".to_string(),
        changed: vec![PathBuf::from("fab.snxout")],
        reopen: Vec::new(),
        projects: Vec::new(),
    };
    let switched = ProjectGitMsg::BranchSwitched {
        project_id: app.document_state.projects[0].id,
        result: Ok(done),
    };
    app.update(switched.into())
}

/// Report what `work` brings; what that starts, not run yet.
fn step(app: &mut Signex, work: Task<Message>) -> Task<Message> {
    let brought = TaskDriver::new().outputs(work).expect("the work ran");
    Task::batch(brought.into_iter().map(|message| app.update(message)))
}

/// Only what the other branch's job makes was written, where it says.
fn assert_written_as_the_other_job_says(dir: &Path) {
    assert!(!dir.join("out").exists(), "the folder of the job left");
    let files: Vec<String> = tree(&dir.join("next")).into_keys().collect();
    assert_eq!(files, ["ProjectA.NET"]);
}

/// The run ended with nothing written, and the person was told `words`.
fn assert_not_written(app: &Signex, dir: &Path, words: &[&str]) {
    let job = dir.join("fab.snxout");
    assert!(!dir.join("out").exists(), "nothing written");
    assert!(!app.output_jobs().runs.is_busy(&job), "it ended");
    let notice = app.document_view.error_notice.as_ref().expect("a notice");
    let text = notice.detail_text(&app.ui_state.i18n);
    let file = job.display().to_string();
    assert!(text.contains(&file), "names the file: {text}");
    assert!(words.iter().all(|word| text.contains(word)), "{text}");
}

/// Whether Messages has a line with every one of `words`.
fn said(caught: &OwnLines, words: &[&str]) -> bool {
    let entries = caught.lines();
    (entries.iter()).any(|entry| words.iter().all(|word| entry.message.contains(word)))
}

/// The read of the job file lands during a checkout, which holds it.
#[test]
fn a_job_read_before_a_switch_is_read_again_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let path = write_job(dir.path(), &job());
    let command = AppCommandId::new("run_output_job").expect("a catalog id");
    let operand = format!("path={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands parse");
    let (asked, read) = app.run_operands(&command, &args);
    let CommandOutcome::Deferred { ticket } = asked else {
        panic!("the run did not wait for its job file: {asked:?}");
    };
    let brought = TaskDriver::new().outputs(read).expect("the job is read");
    begin_switch(&mut app, dir.path());
    let held = Task::batch(brought.into_iter().map(|message| app.update(message)));
    let landed = land_switch(&mut app, dir.path());

    let (outcome, _) = app.settle_deferred(ticket, Task::batch([held, landed]));

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_written_as_the_other_job_says(dir.path());
}

/// The run was asked for while a sheet was being read again.
#[test]
fn a_run_that_waited_reads_its_job_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let read = begin_reload(&mut app, dir.path());
    let waits = start(&mut app, dir.path());
    write_job(dir.path(), &other_job());

    settle(&mut app, read);
    settle(&mut app, waits);

    assert_written_as_the_other_job_says(dir.path());
}

#[test]
fn a_run_that_starts_again_reads_its_job_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let first_step = start(&mut app, dir.path());
    write_job(dir.path(), &other_job());
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert_written_as_the_other_job_says(dir.path());
}

/// Automation keeps the job as it was read at the save.
#[test]
fn a_run_on_save_after_a_switch_reads_its_job_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    write_job(dir.path(), &auto_job(|auto| auto.triggers.on_save = true));
    let asked_by = app.window_subject();
    let scan = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(asked_by));
    let waits = step(&mut app, scan);
    begin_switch(&mut app, dir.path());
    let landed = land_switch(&mut app, dir.path());
    settle(&mut app, landed);

    settle(&mut app, waits);

    assert_written_as_the_other_job_says(dir.path());
}

/// The other branch has `Auto` without the trigger `off` takes away: the run
/// a save began before the switch writes nothing, and Messages says why.
fn assert_not_run_without(set: impl Fn(&mut JobProfile), off: impl Fn(&mut JobProfile), id: &str) {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let path = write_job(dir.path(), &auto_job(&set));
    let asked_by = app.window_subject();
    let scan = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(asked_by));
    let waits = step(&mut app, scan);
    begin_switch(&mut app, dir.path());
    let landed = land_switch(&mut app, dir.path());
    let other = auto_job(|auto| {
        set(auto);
        off(auto);
    });
    write_job(dir.path(), &other);
    settle(&mut app, landed);

    settle(&mut app, waits);

    assert!(!dir.path().join("out").exists(), "{id}: nothing written");
    assert!(!app.output_jobs().runs.is_busy(&path), "{id}: it ended");
    let file = path.display().to_string();
    assert!(
        said(&caught, &[&file, "Auto", "no longer starts it", id]),
        "{id}"
    );
}

#[test]
fn a_run_on_save_does_not_run_when_the_other_branch_has_no_such_trigger() {
    assert_not_run_without(
        |auto| auto.triggers.on_save = true,
        |auto| auto.triggers.on_save = false,
        "on_save",
    );
}

#[test]
fn a_run_to_keep_up_to_date_does_not_run_when_the_other_branch_has_no_such_trigger() {
    assert_not_run_without(
        |auto| auto.triggers.keep_up_to_date = true,
        |auto| auto.triggers.keep_up_to_date = false,
        "keep_up_to_date",
    );
}

/// The trigger is there, but it watches other files than the one saved.
#[test]
fn a_run_on_save_does_not_run_when_the_other_branch_watches_other_files() {
    assert_not_run_without(
        |auto| auto.triggers.on_save = true,
        |auto| auto.triggers.sources = vec!["other.snxsch".to_string()],
        "on_save",
    );
}

/// A run the person started needs no trigger, in either branch.
#[test]
fn a_run_by_hand_of_a_profile_that_lost_its_trigger_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let path = write_job(dir.path(), &auto_job(|auto| auto.triggers.on_save = true));
    let first_step = start_profile(&mut app, path, Some("Auto"));
    let mut other = other_job();
    other.profiles[0].triggers.on_save = false;
    other.profiles[0].triggers.before_close = BeforeClose::Off;
    write_job(dir.path(), &other);
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert_written_as_the_other_job_says(dir.path());
}

/// Only the job that waits is held: another job of the project starts.
#[test]
fn another_job_starts_while_one_waits() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let read = begin_reload(&mut app, dir.path());
    let waits = start(&mut app, dir.path());
    let beside = dir.path().join("beside.snxout");
    super::file::write_output_job(&beside, &other_job()).expect("the job file");

    let second = start_profile(&mut app, beside, None);

    assert_eq!(app.agent.readings.len(), 2, "both wait for the sheet");
    assert!(app.document_view.error_notice.is_none(), "none is refused");
    settle(&mut app, read);
    settle(&mut app, Task::batch([waits, second]));
    assert_eq!(written(dir.path()).len(), 2, "the first");
    assert!(dir.path().join("next").exists(), "the second");
}

#[test]
fn a_run_whose_job_file_is_gone_is_refused_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let first_step = start(&mut app, dir.path());
    std::fs::remove_file(dir.path().join("fab.snxout")).expect("remove the job");
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert_not_written(&app, dir.path(), &[]);
}

#[test]
fn a_run_whose_profile_is_gone_is_refused_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let content = OutputJob {
        profiles: vec![profile("Release", "BOM")],
        ..job()
    };
    let path = write_job(dir.path(), &content);
    let first_step = start_profile(&mut app, path, Some("Release"));
    write_job(dir.path(), &other_job());
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert_not_written(&app, dir.path(), &["no profile named", "Release"]);
    assert!(!dir.path().join("next").exists());
}

/// The rule of the tab: its unsaved edits count over the file.
#[test]
fn a_run_of_a_tab_with_unsaved_edits_starts_again_with_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let path = write_job(dir.path(), &job());
    let first_step = app.start_job_run(StartRun {
        from: JobFrom::tab_now(&app, &path),
        job_path: path.clone(),
        job: job(),
        ask: RunAsk::default(),
        asked_by: app.window_subject(),
        trigger: RunTrigger::Manual,
        waiting: None,
    });
    (app.document_state).set_output_job(path.clone(), Some(other_job()));
    app.document_state.mark_document_dirty(&path);
    reload(&mut app, dir.path());

    settle(&mut app, first_step);

    assert_written_as_the_other_job_says(dir.path());
}

#[test]
fn a_second_run_while_one_waits_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let read = begin_reload(&mut app, dir.path());
    let waits = start(&mut app, dir.path());
    assert_eq!(app.agent.readings.len(), 1, "the run waits");

    let second = start(&mut app, dir.path());

    settle(&mut app, second);
    assert_eq!(app.agent.readings.len(), 1, "one run waits");
    let notice = app.document_view.error_notice.take().expect("a notice");
    let text = notice.detail_text(&app.ui_state.i18n);
    assert!(text.contains("is waiting to start"), "{text}");
    settle(&mut app, read);
    settle(&mut app, waits);
    assert_eq!(written(dir.path()).len(), 2, "one package");
    let job = dir.path().join("fab.snxout");
    assert!(!app.output_jobs().runs.is_busy(&job));
}

/// A run refused after its wait leaves the job free for the next one.
#[test]
fn a_run_refused_while_it_waited_does_not_block_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    app.agent.read_wait = Duration::ZERO;
    let read = begin_reload(&mut app, dir.path());
    let refused = start(&mut app, dir.path());
    settle(&mut app, refused);
    assert_not_written(&app, dir.path(), &["Nothing was written"]);
    settle(&mut app, read);

    let next = start(&mut app, dir.path());
    settle(&mut app, next);

    assert_eq!(written(dir.path()).len(), 2);
}

/// A project that closes leaves no time to read the job file, so a job read
/// before a switch does not run. `held` is one whose read lands during it.
fn assert_not_run_before_close(held: bool) {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let always = |auto: &mut JobProfile| auto.triggers.before_close = BeforeClose::Always;
    let path = write_job(dir.path(), &auto_job(always));
    let asked_by = app.window_subject();
    let scan = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(asked_by));
    let brought = TaskDriver::new().outputs(scan).expect("the jobs are read");
    if held {
        begin_switch(&mut app, dir.path());
    }
    let scanned = Task::batch(brought.into_iter().map(|message| app.update(message)));
    settle(&mut app, scanned);
    if !held {
        begin_switch(&mut app, dir.path());
    }
    let landed = land_switch(&mut app, dir.path());
    settle(&mut app, landed);

    let project = app.document_state.projects[0].id;
    let closing = app.auto_runs_before_close(project);
    settle(&mut app, closing);

    assert!(!dir.path().join("out").exists(), "held: {held}");
    assert!(!dir.path().join("next").exists(), "held: {held}");
    let file = path.display().to_string();
    assert!(said(
        &caught,
        &[&file, "since the last branch switch", "Auto"]
    ));
}

/// A run before close whose project does not come to one state in time: only
/// Messages can say which profile did not run, and why.
#[test]
fn a_run_before_close_refused_after_its_wait_names_its_profile() {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_tab(dir.path());
    let always = |auto: &mut JobProfile| auto.triggers.before_close = BeforeClose::Always;
    let path = write_job(dir.path(), &auto_job(always));
    let asked_by = app.window_subject();
    let scan = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(asked_by));
    settle(&mut app, scan);
    app.agent.read_wait = Duration::ZERO;
    let read = begin_reload(&mut app, dir.path());

    let project = app.document_state.projects[0].id;
    let closing = app.auto_runs_before_close(project);
    settle(&mut app, closing);

    assert!(!dir.path().join("out").exists(), "nothing written");
    let file = path.display().to_string();
    assert!(said(
        &caught,
        &[&file, "Auto", "before_close", "Nothing was written"]
    ));
    settle(&mut app, read);
}

#[test]
fn a_job_not_read_since_a_switch_does_not_run_before_close() {
    assert_not_run_before_close(false);
}

#[test]
fn a_job_read_across_a_switch_does_not_run_before_close() {
    assert_not_run_before_close(true);
}
