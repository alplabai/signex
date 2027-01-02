//! Saving an Export Job draft (#3749): a file changed outside the app since
//! it was read or saved is never overwritten, a run's history record is not
//! taken for such a change, and a call waiting on a save is answered by the
//! write that carries its changes.

use std::path::{Path, PathBuf};

use signex_types::output_job::{
    JobOutput, OutputJob, OutputKind, RunRecord, RunResult, RunTrigger,
};

use super::super::pipeline_tests::{profile_job, write_job};
use super::super::tab::JobTabMsg;
use super::super::tests::project_app;
use super::super::{OutputJobMsg, RunMsg};
use super::JobDocMsg;
use crate::app::command::CommandArgs;
use crate::app::handlers::menu::export::settle;
use crate::app::output_job::file::{
    read_output_job, read_output_job_hashed, recorded_job, write_output_job,
};
use crate::app::state::{ErrorNotice, NoticeAction, verbatim};
use crate::app::{ExportMsg, Message, OverlayMsg, Signex};
use crate::keymap::AppCommandId;
use crate::persist::{ContentHash, DiskDrift};
use crate::task_driver::TaskDriver;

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

/// Ctrl+S writes a clean job's draft too, so a run can end while that
/// write is in flight with nothing unsaved. The record goes into the
/// draft, not into the file under the save, and the write after the save
/// adds it to the file (#3790).
#[test]
fn a_run_ending_during_a_save_of_a_clean_job_is_written_by_the_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    assert!(!app.document_state.is_document_dirty(&job));
    // The save is in flight; its task runs after the run ended.
    let saving = app.save_active_document().expect("the save is asked for");

    let run = app.update(
        JobTabMsg::RunPressed {
            job: job.clone(),
            selected: false,
        }
        .into(),
    );
    settle(&mut app, run);
    assert_eq!(app.document_state.output_jobs[&job].history.len(), 1);
    assert_eq!(
        app.document_state.output_job_saves.waits_for(&job),
        Some(&app.window_subject()),
        "the write after the save carries the record, for the run's person"
    );
    assert_eq!(
        read_output_job(&job).unwrap().history.len(),
        0,
        "the run did not write the file under the save"
    );

    settle(&mut app, saving);
    assert_eq!(read_output_job(&job).unwrap().history.len(), 1);
    assert!(!app.document_state.has_output_job_save(&job));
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
    // The first write is in flight; its task runs below.
    let running = app.write_output_job_draft(&job, None);

    toggle_pdf(&mut app, &job);
    let command = AppCommandId::new("open_output_job").unwrap();
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let queued = app.write_output_job_draft(&job, Some(waiting));
    settle(&mut app, queued);
    let calls = &app.output_jobs().save_calls[&job];
    assert_eq!((calls.waiting.len(), calls.queued.len()), (0, 1));

    // The first write lands; the write after it is not run yet.
    let landed = TaskDriver::new().outputs(running).unwrap();
    let follow_ups: Vec<_> = landed.into_iter().map(|told| app.update(told)).collect();
    let follow_up = iced::Task::batch(follow_ups);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);
    assert_eq!(
        app.output_jobs().save_calls[&job].waiting.len(),
        1,
        "still waiting: its changes are not written yet"
    );
    settle(&mut app, follow_up);
    let calls = &app.output_jobs().save_calls;
    assert!(!calls.contains_key(&job), "answered");
    assert!(!app.document_state.has_output_job_save(&job));
    assert!(read_output_job(&job).unwrap().outputs[0].enabled);
}

/// The job as another program rewrote it.
fn outside_job() -> OutputJob {
    let mut outside = profile_job();
    outside
        .outputs
        .push(JobOutput::new("Outside", OutputKind::Bom));
    outside
}

/// A job opened and edited, its file then rewritten outside the app, and
/// Ctrl+S refused for it.
fn refused_save(dir: &Path) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    let job = write_job(dir, &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    write_output_job(&job, &outside_job()).unwrap();
    let task = app.save_active_document().expect("the save is asked for");
    settle(&mut app, task);
    (app, job)
}

/// The File Changed on Disk card is up for `job`.
fn card_for(app: &Signex, job: &Path) -> bool {
    matches!(
        app.document_view.error_notice.as_ref().and_then(|n| n.action.as_ref()),
        Some(NoticeAction::DiskChanged { path, .. }) if path == job
    )
}

fn choose(app: &mut Signex, choice: OverlayMsg) {
    let task = app.update(Message::Overlay(choice));
    settle(app, task);
}

/// A save refused for an outside change offers the usual choices
/// (Overwrite, Reload, or keep editing), and closing the tab then keeps
/// the unsaved draft.
#[test]
fn a_refused_save_offers_the_file_changed_choices_and_close_keeps_the_draft() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job) = refused_save(dir.path());
    assert!(card_for(&app, &job), "the File Changed on Disk card is up");

    let idx = (app.document_state.tabs.iter())
        .position(|tab| tab.kind.is_output_job() && tab.path == job)
        .expect("the job's tab");
    let task = app.close_tab_parking_dirty(idx);
    settle(&mut app, task);
    let draft = app.document_state.output_jobs.get(&job);
    assert!(
        draft.is_some_and(|draft| !draft.outputs[0].enabled),
        "the draft is kept"
    );
    assert!(app.document_state.is_document_dirty(&job));
    assert!(card_for(&app, &job), "the card still asks");
}

/// Overwrite writes the draft over the outside change.
#[test]
fn overwrite_writes_the_draft_over_the_outside_change() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job) = refused_save(dir.path());
    choose(&mut app, OverlayMsg::DiskConflictOverwriteChosen);
    let saved = read_output_job(&job).unwrap();
    assert!(!saved.outputs[0].enabled, "the draft is written");
    assert_eq!(saved.outputs.len(), profile_job().outputs.len());
    assert!(!app.document_state.is_document_dirty(&job));
}

/// Reload takes the file as it is now: the draft becomes the outside
/// version and reads clean, and the next save lands.
#[test]
fn reload_takes_the_outside_change() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job) = refused_save(dir.path());
    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    assert_eq!(
        app.document_state.output_jobs.get(&job),
        Some(&outside_job())
    );
    assert!(!app.document_state.is_document_dirty(&job));

    toggle_pdf(&mut app, &job);
    let task = app.save_active_document().unwrap();
    settle(&mut app, task);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);
}

/// The job's revision, what a consent ticket on its project hashes.
fn job_revision(app: &mut Signex, job: &Path) -> Option<u64> {
    app.document_state.track_document_revisions();
    let revisions = &app.document_state.dirty_docs.revisions;
    revisions.get(job).map(|(_, revision)| *revision)
}

/// Reload drops the draft's unsaved edits: a change of the job, so its
/// revision moves and a ticket asked before it goes stale (ADR-0008 D7).
#[test]
fn reload_moves_the_jobs_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job) = refused_save(dir.path());
    let before = job_revision(&mut app, &job);
    assert!(before.is_some(), "the edit moved it");

    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    let reloaded = app.document_state.output_jobs.get(&job);
    assert_eq!(reloaded, Some(&outside_job()), "the draft is the file");
    assert_ne!(job_revision(&mut app, &job), before, "the reload moved it");
}

/// A save refused while another card is up is never seen in Messages
/// only: the earlier card stays, and the File Changed on Disk card comes
/// up once it is dismissed.
#[test]
fn a_refused_save_behind_another_card_still_asks() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    write_output_job(&job, &outside_job()).unwrap();
    let earlier = ErrorNotice::export(verbatim("the PDF could not be written"));
    app.document_view.error_notice = Some(earlier.clone());

    let task = app.save_active_document().expect("the save is asked for");
    settle(&mut app, task);
    assert_eq!(
        app.document_view.error_notice.as_ref(),
        Some(&earlier),
        "the earlier card is not lost"
    );

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    assert!(
        card_for(&app, &job),
        "the File Changed on Disk card follows"
    );
    choose(&mut app, OverlayMsg::DiskConflictOverwriteChosen);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled);
    assert!(app.document_view.error_notice.is_none());
}

fn run_record() -> RunRecord {
    RunRecord {
        started: "2026-12-10 10:00:00".into(),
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

/// Add [`run_record`] to `job` on disk: what the file held and holds now.
fn record_on_disk(job: &Path) -> (ContentHash, ContentHash) {
    let found = std::fs::read(job).unwrap();
    let before = ContentHash::of(&found);
    let recorded = recorded_job(job, found, run_record()).unwrap();
    std::fs::write(job, &recorded).unwrap();
    (before, ContentHash::of(&recorded))
}

/// The tab's read took the file before a run record was added to it, and
/// the record's write landed first: the read is not taken as the file's
/// state, so the record is kept and the next save is no outside change.
#[test]
fn a_read_from_before_a_run_record_is_taken_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let before = read_output_job_hashed(&job).unwrap();
    // The tab's read is in flight; what it read is `before`.
    let _reading = app.open_output_job_tab(job.clone());

    app.document_state.output_job_record_begun(&job);

    let write = record_on_disk(&job);
    let recorded = app.update(
        RunMsg::Recorded {
            job: job.clone(),
            result: Ok(write),
        }
        .into(),
    );
    settle(&mut app, recorded);
    let loaded = app.update(
        JobDocMsg::Loaded {
            path: job.clone(),
            result: Ok(before),
        }
        .into(),
    );
    settle(&mut app, loaded);
    let draft = &app.document_state.output_jobs[&job];
    assert_eq!(draft.history.len(), 1, "the draft holds the record");

    toggle_pdf(&mut app, &job);
    let task = app.save_active_document().unwrap();
    settle(&mut app, task);
    let saved = read_output_job(&job).unwrap();
    assert!(!saved.outputs[0].enabled, "the save lands");
    assert_eq!(saved.history.len(), 1, "with the record");
}

/// How many reads of `job` for its tab `messages` hold.
fn reads_for_tab(messages: &[Message], job: &Path) -> usize {
    let read_of_job = |message: &&Message| {
        matches!(
            message,
            Message::Export(ExportMsg::OutputJob(OutputJobMsg::Document(
                JobDocMsg::Loaded { path, .. }
            ))) if path == job
        )
    };
    messages.iter().filter(read_of_job).count()
}

/// The tab's read lands while a run record is still being written: the
/// file is not read again until the record lands, then read once, so no
/// read repeats back to back while the write runs (#3782).
#[test]
fn a_read_landing_during_a_record_write_is_taken_again_once_the_record_lands() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(dir.path(), &profile_job());
    let before = read_output_job_hashed(&job).unwrap();
    // The tab's read is in flight; what it read is `before`.
    let _reading = app.open_output_job_tab(job.clone());
    app.document_state.output_job_record_begun(&job);

    let loaded = app.update(
        JobDocMsg::Loaded {
            path: job.clone(),
            result: Ok(before),
        }
        .into(),
    );
    let messages = TaskDriver::new().outputs(loaded).unwrap();
    assert_eq!(
        reads_for_tab(&messages, &job),
        0,
        "no read while the record is written"
    );
    assert!(!app.document_state.output_jobs.contains_key(&job));

    let write = record_on_disk(&job);
    let recorded = app.update(
        RunMsg::Recorded {
            job: job.clone(),
            result: Ok(write),
        }
        .into(),
    );
    let messages = TaskDriver::new().outputs(recorded).unwrap();
    assert_eq!(
        reads_for_tab(&messages, &job),
        1,
        "read once the record landed"
    );
    for message in messages {
        let task = app.update(message);
        settle(&mut app, task);
    }
    let draft = &app.document_state.output_jobs[&job];
    assert_eq!(draft.history.len(), 1, "the draft holds the record");

    toggle_pdf(&mut app, &job);
    let task = app.save_active_document().unwrap();
    settle(&mut app, task);
    let saved = read_output_job(&job).unwrap();
    assert!(!saved.outputs[0].enabled, "the save lands");
    assert_eq!(saved.history.len(), 1, "with the record");
}

fn save(app: &mut Signex) {
    let task = app.save_active_document().expect("the save is asked for");
    settle(app, task);
}

/// The File Changed on Disk cards of `job`, up or queued.
fn disk_cards(app: &Signex, job: &Path) -> usize {
    let view = &app.document_view;
    (view.error_notice.iter().chain(&view.queued_notices))
        .filter(|notice| {
            matches!(&notice.action, Some(NoticeAction::DiskChanged { path, .. }) if path == job)
        })
        .count()
}

/// A job opened and edited, an Export Failed card up, the file rewritten
/// outside the app and Ctrl+S refused, its card queued behind the first.
/// Also the file's bytes as the job was opened.
fn refused_behind_a_card(dir: &Path) -> (Signex, PathBuf, Vec<u8>) {
    let mut app = project_app(dir);
    let job = write_job(dir, &profile_job());
    let opened = std::fs::read(&job).unwrap();
    open(&mut app, &job);
    toggle_pdf(&mut app, &job);
    let earlier = ErrorNotice::export(verbatim("the PDF could not be written"));
    app.document_view.error_notice = Some(earlier);
    write_output_job(&job, &outside_job()).unwrap();
    save(&mut app);
    assert_eq!(disk_cards(&app, &job), 1, "the card is queued");
    (app, job, opened)
}

/// Two refusals of one job, changed and then gone, leave one card: the
/// newer one, which says the file is gone.
#[test]
fn a_newer_refusal_replaces_the_queued_card() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, _) = refused_behind_a_card(dir.path());
    std::fs::remove_file(&job).unwrap();
    save(&mut app);
    assert_eq!(disk_cards(&app, &job), 1, "one card for the job");

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    assert!(card_for(&app, &job), "the card follows");
    let action = (app.document_view.error_notice.as_ref()).and_then(|n| n.action.as_ref());
    assert!(
        matches!(action, Some(NoticeAction::DiskChanged { drift, .. }) if *drift == DiskDrift::Missing),
        "the card says the file is gone: {action:?}"
    );
}

/// A save that lands after a refusal drops the refusal's queued card, so
/// no Overwrite is offered over what the save wrote.
#[test]
fn a_save_after_a_refusal_leaves_no_card() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, opened) = refused_behind_a_card(dir.path());
    std::fs::write(&job, &opened).unwrap();
    save(&mut app);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled, "saved");
    assert_eq!(disk_cards(&app, &job), 0, "the queued card is dropped");

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    assert!(app.document_view.error_notice.is_none(), "no card follows");
}

/// Closing the job's tab drops its queued card; the draft stays held.
#[test]
fn closing_the_tab_leaves_no_queued_card() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, _) = refused_behind_a_card(dir.path());
    let idx = (app.document_state.tabs.iter())
        .position(|tab| tab.kind.is_output_job() && tab.path == job)
        .expect("the job's tab");
    let task = app.close_tab_parking_dirty(idx);
    settle(&mut app, task);
    assert_eq!(disk_cards(&app, &job), 0, "the queued card is dropped");
    assert!(
        app.document_state.is_document_dirty(&job),
        "the draft stays"
    );

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    assert!(app.document_view.error_notice.is_none(), "no card follows");
}

/// A queued card is compared with the file again when its turn comes: the
/// file holds what the job was opened from again, so no card shows and
/// the draft keeps its edits for the next save.
#[test]
fn a_queued_card_is_compared_with_the_file_before_it_shows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, opened) = refused_behind_a_card(dir.path());
    std::fs::write(&job, &opened).unwrap();

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    assert!(app.document_view.error_notice.is_none(), "no stale card");
    assert_eq!(disk_cards(&app, &job), 0);
    assert!(app.document_state.is_document_dirty(&job));
}

/// How the File Changed on Disk card that is up says the file differs.
fn card_drift(app: &Signex) -> Option<DiskDrift> {
    match (app.document_view.error_notice.as_ref())?.action.as_ref()? {
        NoticeAction::DiskChanged { drift, .. } => Some(*drift),
        _ => None,
    }
}

/// A queued card whose file cannot be compared again shows as it was
/// queued, so the refusal is not lost (#3781).
#[test]
fn a_queued_card_whose_file_cannot_be_read_shows_as_queued() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, _) = refused_behind_a_card(dir.path());
    // The dismissal starts the re-check read; its task is not run here.
    let _rechecking = app.update(Message::Overlay(OverlayMsg::DismissErrorNotice));
    assert!(
        app.document_view.error_notice.is_none(),
        "the card waits for its re-check"
    );

    let task = app.update(
        JobDocMsg::DiskCardRechecked {
            path: job.clone(),
            result: Err("Access is denied. (os error 5)".into()),
        }
        .into(),
    );
    settle(&mut app, task);
    assert!(card_for(&app, &job), "the card shows");
    assert_eq!(
        card_drift(&app),
        Some(DiskDrift::Changed),
        "as it was queued"
    );
    assert!(app.document_view.disk_card_recheck.is_none());
    assert_eq!(disk_cards(&app, &job), 1);
}

/// A second refusal of a job whose card is up replaces that card: one card
/// for the job, saying the file is gone now (#3781).
#[test]
fn a_newer_refusal_replaces_the_card_that_is_up() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job) = refused_save(dir.path());
    assert_eq!(card_drift(&app), Some(DiskDrift::Changed));

    std::fs::remove_file(&job).unwrap();
    save(&mut app);
    assert!(card_for(&app, &job), "the card is still up");
    assert_eq!(card_drift(&app), Some(DiskDrift::Missing), "the newer one");
    assert_eq!(disk_cards(&app, &job), 1, "one card for the job");
    assert!(app.document_view.queued_notices.is_empty());
}

/// A queued card's re-check waits while the job is being saved: the save
/// that lands drops the card, so it never shows over what was written
/// (#3781).
#[test]
fn a_queued_cards_recheck_waits_while_the_job_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, job, opened) = refused_behind_a_card(dir.path());
    std::fs::write(&job, &opened).unwrap();
    // The save is in flight; its task runs after the dismissal.
    let saving = app.write_output_job_draft(&job, None);

    choose(&mut app, OverlayMsg::DismissErrorNotice);
    let due = app.document_view.disk_card_recheck.as_ref();
    assert!(
        due.is_some_and(|due| !due.reading),
        "the re-check has not started: {due:?}"
    );
    assert!(app.document_view.error_notice.is_none());

    settle(&mut app, saving);
    assert!(!read_output_job(&job).unwrap().outputs[0].enabled, "saved");
    assert!(app.document_view.disk_card_recheck.is_none());
    assert!(app.document_view.error_notice.is_none(), "no card shows");
    assert_eq!(disk_cards(&app, &job), 0);
}
