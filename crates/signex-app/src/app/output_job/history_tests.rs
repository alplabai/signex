//! A run kept in the history of a job whose tab is open (#3275): the file
//! keeps its comments as it does with the tab closed, the draft holds the
//! same record, and a draft with unsaved edits is not written by the run.

use std::path::Path;

use signex_types::output_job::RunTrigger;

use super::pipeline_tests::{profile_job, start, validated, write_job};
use super::tab::JobTabMsg;
use super::tests::project_app;
use crate::app::handlers::menu::export::settle;
use crate::app::output_job::file::read_output_job;
use crate::app::{Message, Signex};

const COMMENT: &str = "# Fab outputs for rev B: ask before changing the folder.";

/// The job file of `profile_job` with a comment line on top.
fn write_commented_job(dir: &Path) -> std::path::PathBuf {
    let job = write_job(dir, &profile_job());
    let text = std::fs::read_to_string(&job).expect("the job file");
    std::fs::write(&job, format!("{COMMENT}\n{text}")).expect("the comment");
    job
}

fn open(app: &mut Signex, job: &Path) {
    let task = app.open_output_job_tab(job.to_path_buf());
    settle(app, task);
}

/// A run from a clean, open tab keeps its record in the file and the draft,
/// and the file's comment stays.
#[test]
fn a_run_from_an_open_clean_tab_keeps_the_job_files_comments() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_commented_job(dir.path());
    open(&mut app, &job);
    assert!(!app.document_state.is_document_dirty(&job));
    let task = app.update(Message::from(JobTabMsg::RunPressed {
        job: job.clone(),
        selected: false,
    }));
    settle(&mut app, task);
    let text = std::fs::read_to_string(&job).expect("the job file");
    assert!(
        text.contains(COMMENT),
        "the history record keeps the file's comment:\n{text}"
    );
    let saved = read_output_job(&job).unwrap();
    assert_eq!(saved.history.len(), 1);
    assert_eq!(saved.history[0].trigger, RunTrigger::Manual);
    let draft = &app.document_state.output_jobs[&job];
    assert_eq!(draft, &saved, "the draft holds what the file holds");
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A run that ends while the open tab has unsaved edits keeps its record in
/// the draft only: neither the edits nor the record reach the file until
/// Save.
#[test]
fn a_run_ending_on_a_dirty_tab_writes_nothing_until_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles[0].validate = true;
    let job = write_job(dir.path(), &content);
    open(&mut app, &job);
    let run = start(&mut app, &job, content.clone(), RunTrigger::Manual);
    let task = app.update(Message::from(JobTabMsg::OutputEnabledToggled {
        job: job.clone(),
        name: "PDF".into(),
    }));
    settle(&mut app, task);
    assert!(app.document_state.is_document_dirty(&job));
    let task = validated(&mut app, run, 1);
    settle(&mut app, task);
    assert_eq!(
        read_output_job(&job).unwrap(),
        content,
        "the file as it was"
    );
    let draft = &app.document_state.output_jobs[&job];
    assert_eq!(draft.history.len(), 1, "the draft holds the record");
    assert!(!draft.outputs[0].enabled, "and the edit");
    assert!(app.document_state.is_document_dirty(&job));
}
