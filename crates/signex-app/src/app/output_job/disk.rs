//! An Export Job save that found its file changed outside the app (#3749):
//! the File Changed on Disk card offers Overwrite and Reload, as a sheet's
//! does, and dismissing it keeps editing. The draft stays held, with or
//! without its tab, until it is saved, reloaded or discarded. A card queued
//! behind another is compared with the file again before it shows.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::output_job::OutputJob;

use super::document::JobDocMsg;
use super::draft_save::DraftSave;
use super::file::read_output_job_hashed;
use crate::app::state::ErrorNotice;
use crate::app::{Message, Signex};
use crate::persist::{ContentHash, DiskDrift};

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Signex {
    /// Raise the File Changed on Disk card for `job`. A card already up
    /// stays, and this one follows it once it closes, so a refused save is
    /// never left to Messages only.
    pub(super) fn raise_output_job_disk_conflict(&mut self, job: PathBuf, drift: DiskDrift) {
        raise_output_job_disk_conflict(self, job, drift)
    }

    /// Compare the file of the queued File Changed on Disk card whose turn
    /// came with its last read or save, off the UI thread. It waits while
    /// the job is being saved or a run record is added to it: that write
    /// drops or replaces the card.
    pub(crate) fn start_disk_card_recheck(&mut self) -> Task<Message> {
        start_disk_card_recheck(self)
    }

    /// The re-check landed: the card shows with the file's difference now,
    /// goes when the file holds its last read or save again, and shows as
    /// queued when the file could not be read.
    pub(super) fn output_job_disk_card_rechecked(
        &mut self,
        path: PathBuf,
        result: Result<Option<DiskDrift>, String>,
    ) {
        output_job_disk_card_rechecked(self, path, result)
    }

    /// The card's Overwrite for the Export Job at `path`: write its draft
    /// over the version the refused save found. `None` when no draft of `path` is held.
    pub(crate) fn overwrite_output_job_at(&mut self, path: &Path) -> Option<Task<Message>> {
        overwrite_output_job_at(self, path)
    }

    /// The card's Reload for the Export Job at `path`: read the file off the
    /// UI thread; the draft is replaced only once the read lands. `None`
    /// when no draft of `path` is held.
    pub(crate) fn reload_output_job_at(&mut self, path: &Path) -> Option<Task<Message>> {
        reload_output_job_at(self, path)
    }

    /// The Reload read landed. The draft becomes the file only when the
    /// read succeeded and the draft is still `draft`, with no save under
    /// way; otherwise the edits stay and the card asks again.
    pub(super) fn output_job_reloaded(
        &mut self,
        path: PathBuf,
        draft: OutputJob,
        result: Result<(OutputJob, ContentHash), String>,
    ) -> Task<Message> {
        output_job_reloaded(self, path, draft, result)
    }
}

fn raise_output_job_disk_conflict(app: &mut Signex, job: PathBuf, drift: DiskDrift) {
    if app.document_view.error_notice.is_some() {
        crate::diagnostics::log_info(format!(
            "Export Job {}: the File Changed on Disk card follows the card that is up",
            file_name(&job)
        ));
    }
    let notice = ErrorNotice::disk_changed(job, drift);
    app.document_view.raise_or_queue_notice(notice);
}

fn start_disk_card_recheck(app: &mut Signex) -> Task<Message> {
    let due = app.document_view.disk_card_recheck.as_ref();
    let Some(path) = due.filter(|due| !due.reading).and_then(|due| due.path()) else {
        return Task::none();
    };
    let path = path.to_path_buf();
    let docs = &app.document_state;
    if docs.has_output_job_save(&path) || docs.is_output_job_recording(&path) {
        return Task::none();
    }
    let Some(baseline) = app.document_state.document_saves.baseline(&path) else {
        // Nothing to compare with: the save found a file no read or save of
        // the draft put there, so the card shows as it was.
        if let Some(due) = app.document_view.disk_card_recheck.take() {
            app.document_view.raise_or_queue_notice(due.notice);
        }
        return Task::none();
    };
    if let Some(due) = app.document_view.disk_card_recheck.as_mut() {
        due.reading = true;
    }
    let reading = path.clone();
    Task::perform(
        crate::io_ports::worker::run_job(move || {
            crate::persist::drift_from(&reading, &[baseline]).map_err(|e| e.to_string())
        }),
        move |result| {
            Message::from(JobDocMsg::DiskCardRechecked {
                path,
                result: result.and_then(|drift| drift),
            })
        },
    )
}

fn output_job_disk_card_rechecked(
    app: &mut Signex,
    path: PathBuf,
    result: Result<Option<DiskDrift>, String>,
) {
    let view = &mut app.document_view;
    let current = (view.disk_card_recheck.as_ref())
        .is_some_and(|due| due.reading && due.path() == Some(path.as_path()));
    if !current {
        return;
    }
    let Some(due) = view.disk_card_recheck.take() else {
        return;
    };
    let name = file_name(&path);
    match result {
        Ok(Some(drift)) => view.raise_or_queue_notice(ErrorNotice::disk_changed(path, drift)),
        Ok(None) => {
            crate::diagnostics::log_info(format!(
                "Export Job {name} holds its last read or save again; its File Changed on \
                     Disk card was dropped"
            ));
            if view.error_notice.is_none() {
                view.show_next_queued_notice();
            }
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Export Job {name} could not be compared again ({why}); its File Changed \
                     on Disk card shows as it was"
            ));
            view.raise_or_queue_notice(due.notice);
        }
    }
}

fn overwrite_output_job_at(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    if !app.document_state.output_jobs.contains_key(path) {
        return None;
    }
    crate::diagnostics::log_info(format!(
        "Export Job {}: overwriting the file as the user chose",
        file_name(path)
    ));
    let save = DraftSave {
        overwrite: true,
        ..DraftSave::asked_by(app.command_subject())
    };
    Some(app.write_job_draft_for(path, save))
}

fn reload_output_job_at(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let draft = app.document_state.output_jobs.get(path)?.clone();
    if app.document_state.has_output_job_save(path) {
        crate::diagnostics::log_warning(format!(
            "Export Job {} is still saving; reload it once the write finishes",
            file_name(path)
        ));
        return Some(Task::none());
    }
    let reading = path.to_path_buf();
    let path = path.to_path_buf();
    Some(Task::perform(
        crate::io_ports::worker::run_job(move || {
            read_output_job_hashed(&reading).map_err(|e| e.to_string())
        }),
        move |result| {
            Message::from(JobDocMsg::Reloaded {
                path,
                draft: Box::new(draft),
                result: result.and_then(|read| read),
            })
        },
    ))
}

fn output_job_reloaded(
    app: &mut Signex,
    path: PathBuf,
    draft: OutputJob,
    result: Result<(OutputJob, ContentHash), String>,
) -> Task<Message> {
    let name = file_name(&path);
    let (job, hash) = match result {
        Ok(read) => read,
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Export Job {name} was not reloaded: {why}; the draft keeps its edits"
            ));
            return Task::none();
        }
    };
    let unchanged = app.document_state.output_jobs.get(&path) == Some(&draft);
    if !unchanged || app.document_state.has_output_job_save(&path) {
        crate::diagnostics::log_warning(format!(
            "Export Job {name} was edited or saved while it reloaded; the edits were kept, \
                 nothing was reloaded"
        ));
        app.raise_output_job_disk_conflict(path, DiskDrift::Changed);
        return Task::none();
    }
    app.document_state
        .set_save_baseline_from_read(path.clone(), hash);
    app.document_view.drop_disk_cards(&path);
    let found_at = app.document_state.read_revision();
    (app.output_jobs_mut().auto).remember(&path, &job, found_at);
    app.document_state.mark_document_clean(&path);
    // The edits it drops are a change of the job (ADR-0008 D7).
    app.document_state.note_document_changed(&path);
    let held = app.has_output_job_tab(&path).then_some(job);
    app.document_state.set_output_job(path.clone(), held);
    crate::diagnostics::log_info(format!(
        "Export Job {name} reloaded from disk as the user chose; the unsaved edits were \
             dropped"
    ));
    // The dropped edits' recovery copy goes with them (#4512).
    app.drop_copy_of_saved(&path)
}
