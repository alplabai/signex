//! An Export Job file is written through the document store (write-ledger.md,
//! Stage D): the draft's save, the run record, a command's edit and a new
//! job, for the subject that asked, over no version it did not see.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::output_job::{JobOutput, OutputJob, OutputKind};

use super::file::{read_output_job, write_output_job};
use super::pipeline_tests::{profile_job, write_job};
use super::tab::JobTabMsg;
use super::tests::{headless, project_app, refusal, unbound_project_app};
use crate::app::agent::Origin;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::settle;
use crate::app::state::NoticeAction;
use crate::app::{Message, OverlayMsg, Signex};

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

fn save(app: &mut Signex) {
    let task = app.save_active_document().expect("the save is asked for");
    settle(app, task);
}

/// The job as another program rewrote it, with `name` added.
fn outside_job(name: &str) -> OutputJob {
    let mut outside = profile_job();
    outside.outputs.push(JobOutput::new(name, OutputKind::Bom));
    outside
}

fn run_from_the_tab(app: &mut Signex, job: &Path) -> Task<Message> {
    app.update(
        JobTabMsg::RunPressed {
            job: job.to_path_buf(),
            selected: false,
        }
        .into(),
    )
}

/// A project whose folder is not bound: Ctrl+S is refused with Save Project
/// As on the card and the draft stays unsaved; a command's edit and a new
/// job are refused too, and nothing is written.
#[test]
fn an_unbound_projects_jobs_are_refused_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = unbound_project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let path = format!("path={}", job.display());
    let edit = headless(&mut app, "add_job_output", &[path.as_str(), "kind=odb"]);
    assert!(!refusal(&edit).is_empty(), "{edit:?}");
    let other = dir.path().join("other.snxout");
    let new = format!("path={}", other.display());
    let made = headless(&mut app, "new_output_job", &[new.as_str()]);
    assert!(!refusal(&made).is_empty(), "{made:?}");
    assert!(!other.exists());

    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    let begun = app.update(Message::File(crate::app::FileMsg::Save));
    settle(&mut app, begun);
    assert_eq!(read_output_job(&job).unwrap(), profile_job());
    assert!(app.document_state.is_document_dirty(&job));
    let project = app.document_state.projects[0].id;
    let card = app.document_view.error_notice.as_ref().expect("a card");
    assert_eq!(card.action, Some(NoticeAction::SaveProjectAs { project }));
}

/// Overwrite replaces the version the card showed; a later change made
/// before the click is kept, and the card asks again.
#[test]
fn overwrite_replaces_only_the_version_it_showed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    write_output_job(&job, &outside_job("First")).unwrap();
    save(&mut app);

    write_output_job(&job, &outside_job("Second")).unwrap();
    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen));
    settle(&mut app, task);
    assert_eq!(read_output_job(&job).unwrap(), outside_job("Second"));
    assert!(app.document_state.is_document_dirty(&job));

    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictOverwriteChosen));
    settle(&mut app, task);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A new job's first save replaces no file that appeared at its path.
#[test]
fn a_new_jobs_first_save_replaces_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job: PathBuf = dir.path().join("fab.snxout");
    let task = app.new_output_job_draft(job.clone(), None);
    settle(&mut app, task);
    write_output_job(&job, &outside_job("Theirs")).unwrap();
    save(&mut app);
    assert_eq!(read_output_job(&job).unwrap(), outside_job("Theirs"));
    assert!(app.document_state.is_document_dirty(&job));
}

/// A run record is added to a file changed outside, the change kept; it is
/// no reason to replace that file, so the next save still refuses.
#[test]
fn a_record_keeps_an_outside_change_and_the_next_save_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    write_output_job(&job, &outside_job("Theirs")).unwrap();
    let run = run_from_the_tab(&mut app, &job);
    settle(&mut app, run);
    let read = read_output_job(&job).unwrap();
    assert_eq!(read.history.len(), 1, "the record is kept");
    assert_eq!(read.outputs, outside_job("Theirs").outputs);

    toggle_pdf(&mut app, &job);
    save(&mut app);
    assert_eq!(read_output_job(&job).unwrap().outputs, read.outputs);
    assert!(app.document_state.is_document_dirty(&job));
}

/// A profile an agent's save starts runs, and keeps its record, for the
/// agent; not for the window's person.
#[test]
fn a_run_after_an_agents_save_is_the_agents() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles[0].triggers.on_save = true;
    content.profiles[0].triggers.wait_seconds = 0;
    let job = write_job(dir.path(), &content);
    let agent = app.subject_of(&Origin::agent(None));
    let task = app.auto_runs_after_save(&dir.path().join("main.snxsch"), Some(agent.clone()));
    settle(&mut app, task);

    let run = app.output_jobs().runs.latest(&job).expect("a run");
    assert_eq!(run.asked_by, agent);
    assert_ne!(agent, app.window_subject());
    assert_eq!(read_output_job(&job).unwrap().history.len(), 1);
}

/// The person's save of a board starts an on-save profile for the person.
#[test]
fn a_run_after_the_persons_board_save_is_the_persons() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles[0].triggers.on_save = true;
    content.profiles[0].triggers.wait_seconds = 0;
    let job = write_job(dir.path(), &content);
    let board = dir.path().join("main.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("main.snxpcb".into());
    app.open_pcb_tab(board.clone(), "main".into(), empty_board());
    app.document_state.mark_document_dirty(&board);
    let task = app.update(Message::File(crate::app::FileMsg::Save));
    settle(&mut app, task);

    assert!(board.is_file(), "the board was saved");
    let run = app.output_jobs().runs.latest(&job).expect("a run");
    assert_eq!(run.asked_by, app.window_subject());
}

/// A save an agent asked waits behind the write that runs; once the person
/// asks too, it runs for the person.
#[test]
fn a_waiting_job_save_runs_for_the_person_once_they_ask() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    let person = app.window_subject();
    let agent = app.agent_subject();
    let again = |app: &Signex| {
        let saves = &app.document_state.output_job_saves;
        saves.waits_for(&job).cloned()
    };

    let first = app.begin_output_job_save(&job, person.clone(), None);
    let queued = app.begin_output_job_save(&job, agent.clone(), None);
    assert_eq!(again(&app), Some(agent.clone()));
    let asked = app.begin_output_job_save(&job, person.clone(), None);
    assert_eq!(again(&app), Some(person.clone()));
    let later = app.begin_output_job_save(&job, agent, None);
    assert_eq!(again(&app), Some(person));

    let all = [first, queued, asked, later].map(|task| task.expect("asked"));
    settle(&mut app, Task::batch(all));
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);
    assert!(!app.document_state.is_document_dirty(&job));
}

/// A save that does not say who asked starts no profile, as the agent or
/// anyone else; its outputs are out of date all the same.
#[test]
fn a_save_without_an_asker_runs_nothing_and_marks_the_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let mut content = profile_job();
    content.profiles[0].triggers.on_save = true;
    content.profiles[0].triggers.wait_seconds = 0;
    let job = write_job(dir.path(), &content);
    let task = app.auto_runs_after_save(&dir.path().join("main.snxsch"), None);
    settle(&mut app, task);

    assert!(app.output_jobs().runs.latest(&job).is_none());
    assert_eq!(app.output_jobs().auto.stale_count(&job, &["PDF".into()]), 1);
}
