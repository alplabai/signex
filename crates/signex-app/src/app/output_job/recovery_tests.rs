//! #4512: restoring the recovery copy of an Export Job starts no run, at once
//! or later, and keeps the runs its history gained since the copy. What
//! happens to the copy itself is in `handlers/autosave_slice_docs_tests.rs`.

use std::path::{Path, PathBuf};

use signex_types::output_job::{
    BeforeClose, JobOutput, JobProfile, OutputJob, OutputKind, RunRecord, RunResult, RunTrigger,
    encode_output_job,
};

use super::ListPurpose;
use super::pipeline_tests::write_job;
use super::tests::project_app;
use crate::app::handlers::menu::export::settle;
use crate::app::output_job::file::read_output_job;
use crate::app::{Message, Signex};
use crate::autosave::{AutosaveMsg, RecoveryChoice, sidecar};

/// A job with one PDF; `on_save` runs it after every save, with no wait.
fn pdf_job(on_save: bool) -> OutputJob {
    let mut profile = JobProfile::new("Auto", vec!["PDF".into()]);
    profile.validate = false;
    profile.triggers.on_save = on_save;
    profile.triggers.wait_seconds = 0;
    OutputJob {
        outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
        profiles: vec![profile],
        ..OutputJob::default()
    }
}

/// A run with `file` as the saved job, open, and the prompt up for `copy`.
/// Without a `file` the job is a new one that was never saved.
fn offered(dir: &Path, file: Option<&OutputJob>, copy: &OutputJob) -> (Signex, PathBuf) {
    let project = dir.join("p");
    std::fs::create_dir(&project).expect("the project folder");
    let mut app = project_app(&project);
    let job = match file {
        Some(file) => write_job(&project, file),
        None => project.join("ProjectA.snxout"),
    };
    let recovery = dir.join("recovery");
    let text = encode_output_job(copy).expect("encodes");
    std::fs::create_dir(&recovery).expect("the recovery folder");
    let copy = match file {
        Some(_) => sidecar::sidecar_path(&recovery, &job),
        None => sidecar::never_saved_path(&recovery, &job, None),
    };
    std::fs::write(copy, text).expect("the copy");
    app.document_state.autosave.set_dir(Some(recovery));
    app.ui_state.autosave_enabled = true;
    let open = match file {
        Some(_) => app.open_output_job_tab(job.clone()),
        None => app.list_project_jobs(ListPurpose::New),
    };
    settle(&mut app, open);
    let checks = app.update(Message::noop());
    settle(&mut app, checks);
    let offer = app.document_state.autosave.current_offer();
    assert_eq!(offer.map(|offer| &offer.path), Some(&job), "offered");
    (app, job)
}

fn restore(app: &mut Signex) {
    let answer = AutosaveMsg::Recovery(RecoveryChoice::Restore);
    let task = app.update(Message::Autosave(answer));
    settle(app, task);
}

fn sheet_saved(app: &mut Signex, job: &Path) {
    let sheet = job.with_file_name("main.snxsch");
    let task = app.auto_runs_after_save(&sheet, Some(app.window_subject()));
    settle(app, task);
}

/// The copy would run on every save. Restored, it runs neither at once nor
/// when a sheet is saved: automation goes by the saved job. Once the person
/// has saved the job, the next save of a sheet runs it.
#[test]
fn a_restored_job_runs_nothing_until_it_is_saved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, job) = offered(dir.path(), Some(&pdf_job(false)), &pdf_job(true));
    let out = job.with_file_name("out");

    restore(&mut app);
    assert_eq!(app.document_state.output_jobs[&job], pdf_job(true));
    assert!(app.document_state.is_document_dirty(&job));
    assert!(app.output_jobs().runs.latest(&job).is_none(), "no run");

    let tick = app.update(Message::Autosave(AutosaveMsg::Ticked));
    settle(&mut app, tick);
    sheet_saved(&mut app, &job);
    assert!(app.output_jobs().runs.latest(&job).is_none(), "still none");
    assert!(!out.exists(), "no output");
    assert_eq!(read_output_job(&job).expect("reads"), pdf_job(false));

    let save = app.save_active_document().expect("the save starts");
    settle(&mut app, save);
    assert!(app.output_jobs().runs.latest(&job).is_none(), "nor a save");
    assert!(!out.exists());
    sheet_saved(&mut app, &job);
    assert!(out.join("ProjectA.pdf").is_file(), "as the saved job asks");
}

/// A copy with every trigger on starts no run while the job is unsaved: not
/// at the restore, at a tick, at a save of a sheet, or before the project
/// closes. The job may have a file, which asks for no run, or none.
#[test]
fn no_trigger_of_a_recovered_job_fires_while_it_is_unsaved() {
    let mut copy = pdf_job(true);
    let triggers = &mut copy.profiles[0].triggers;
    triggers.keep_up_to_date = true;
    triggers.before_close = BeforeClose::Always;
    for file in [Some(pdf_job(false)), None] {
        let what = if file.is_some() {
            "saved"
        } else {
            "never saved"
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, job) = offered(dir.path(), file.as_ref(), &copy);
        let out = job.with_file_name("out");
        let assert_no_run = |app: &Signex, when: &str| {
            let run = app.output_jobs().runs.latest(&job);
            assert!(run.is_none() && !out.exists(), "{what}: {when}");
        };

        restore(&mut app);
        assert_eq!(app.document_state.output_jobs[&job], copy, "{what}");
        assert_no_run(&app, "the restore");
        let tick = app.update(Message::Autosave(AutosaveMsg::Ticked));
        settle(&mut app, tick);
        assert_no_run(&app, "a tick");
        sheet_saved(&mut app, &job);
        assert_no_run(&app, "a save of a sheet");
        let project = app.document_state.projects[0].id;
        let closing = app.auto_runs_before_close(project);
        settle(&mut app, closing);
        assert_no_run(&app, "before closing");
    }
}

/// The run of a started job, by when it started.
fn run_at(started: &str) -> RunRecord {
    RunRecord {
        started: started.into(),
        profile: None,
        variant: "Base".into(),
        trigger: RunTrigger::Manual,
        result: RunResult::Complete,
        outputs: 1,
        files: 1,
        warnings: 0,
        errors: 0,
        seconds: 1,
        folder: "out".into(),
        zip: None,
        stopped_at: None,
        reason: None,
        viewable: Vec::new(),
        warning_lines: Vec::new(),
        unknown: Default::default(),
    }
}

/// The restored job has the runs of both histories: one written to the file
/// after the copy, one that only the copy has, and each of two that parted.
#[test]
fn a_restore_loses_no_run_of_the_history() {
    let first = run_at("2026-12-10 10:00:00");
    let second = run_at("2026-12-11 10:00:00");
    let third = run_at("2026-12-12 10:00:00");
    let with = |on_save, history: &[RunRecord]| OutputJob {
        history: history.to_vec(),
        ..pdf_job(on_save)
    };
    let short = [first.clone()];
    let long = [second.clone(), first.clone()];
    let parted = [third.clone(), first.clone()];
    let all = [third, second, first];
    // The file's history, the copy's, and the restored one.
    let cases: [[&[RunRecord]; 3]; 4] = [
        [&long, &short, &long],
        [&short, &long, &long],
        [&long, &[], &long],
        [&parted, &long, &all],
    ];
    for [file, copy, restored] in cases {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, job) = offered(dir.path(), Some(&with(false, file)), &with(true, copy));
        restore(&mut app);
        assert_eq!(app.document_state.output_jobs[&job], with(true, restored));
    }
}
