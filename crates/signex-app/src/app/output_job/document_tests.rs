//! Saving an Export Job draft (#3749): a file changed outside the app since
//! it was read or saved is never overwritten, a run's history record is not
//! taken for such a change, and a call waiting on a save is answered by the
//! write that carries its changes.

use std::path::Path;

use signex_types::output_job::{JobOutput, OutputKind};

use super::super::pipeline_tests::{profile_job, write_job};
use super::super::tab::JobTabMsg;
use super::super::tests::project_app;
use super::JobDocMsg;
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::handlers::menu::export::settle;
use crate::app::output_job::file::{read_output_job, write_output_job};
use crate::keymap::AppCommandId;
use crate::persist::{ContentHash, SaveOutcome};

fn open(app: &mut Signex, job: &Path) {
    let task = app.open_output_job_tab(job.to_path_buf());
    settle(app, task);
}

fn toggle_pdf(app: &mut Signex, job: &Path) {
    let task = app.update(
        JobTabMsg::OutputEnabledToggled {
            job: job.to_path_buf(),
            name: "PDF".into(),
        }
        .into(),
    );
    settle(app, task);
}

/// Another program rewrote the job after it was opened: Ctrl+S keeps that
/// file and the draft stays unsaved.
#[test]
fn a_save_never_overwrites_a_job_changed_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);

    let mut outside = profile_job();
    outside
        .outputs
        .push(JobOutput::new("Outside", OutputKind::Bom));
    write_output_job(&job, &outside).unwrap();

    let task = app.save_active_document().expect("the save is asked for");
    settle(&mut app, task);
    assert_eq!(
        read_output_job(&job).unwrap(),
        outside,
        "the outside change is kept"
    );
    assert!(app.document_state.is_document_dirty(&job));
}

/// The app's own writes are no outside change: two saves in a row, and a
/// save after a run kept its record in the file, both land.
#[test]
fn the_apps_own_writes_are_no_outside_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    let task = app.save_active_document().unwrap();
    settle(&mut app, task);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);

    // A run from a clean tab adds its record to the file itself.
    let task = app.update(
        JobTabMsg::RunPressed {
            job: job.clone(),
            selected: false,
        }
        .into(),
    );
    settle(&mut app, task);
    assert_eq!(read_output_job(&job).unwrap().history.len(), 1);

    toggle_pdf(&mut app, &job);
    let task = app.save_active_document().unwrap();
    settle(&mut app, task);
    let saved = read_output_job(&job).unwrap();
    assert!(saved.outputs[0].enabled, "the second edit is written");
    assert_eq!(saved.history.len(), 1);
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A call that asks for a save while an earlier write runs waits for the
/// follow-up write that carries its changes, not for the earlier one.
#[test]
fn a_save_asked_during_a_write_waits_for_its_own_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    let first = app.document_state.output_jobs[&job].clone();
    // The first write is in flight; its task is never run here.
    let _running = app.write_output_job_draft(&job, None);

    toggle_pdf(&mut app, &job);
    let command = AppCommandId::new("open_output_job").unwrap();
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let queued = app.write_output_job_draft(&job, Some(waiting));
    settle(&mut app, queued);
    let slot = &app.output_jobs().saves[&job];
    assert_eq!((slot.waiting.len(), slot.queued.len()), (0, 1));

    // The first write lands: what it wrote is what the file holds.
    let on_disk = std::fs::read(&job).unwrap();
    let follow_up = app.update(
        JobDocMsg::Written {
            path: job.clone(),
            saved: Box::new(first),
            hash: ContentHash::of(&on_disk),
            result: Ok(SaveOutcome::Written),
            hold: None,
        }
        .into(),
    );
    assert_eq!(
        app.output_jobs().saves[&job].waiting.len(),
        1,
        "still waiting: its changes are not written yet"
    );
    settle(&mut app, follow_up);
    assert!(!app.output_jobs().saves.contains_key(&job), "answered");
    assert!(read_output_job(&job).unwrap().outputs[0].enabled);
}
