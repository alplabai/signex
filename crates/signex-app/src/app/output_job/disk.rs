//! An Export Job save that found its file changed outside the app (#3749):
//! the File Changed on Disk card offers Overwrite and Reload, as a sheet's
//! does, and dismissing it keeps editing. The draft stays held, with or
//! without its tab, until it is saved, reloaded or discarded.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::output_job::OutputJob;

use super::document::JobDocMsg;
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
        if self.document_view.error_notice.is_some() {
            crate::diagnostics::log_info(format!(
                "Export Job {}: the File Changed on Disk card follows the card that is up",
                file_name(&job)
            ));
        }
        let notice = ErrorNotice::disk_changed(job, drift);
        self.document_view.raise_or_queue_notice(notice);
    }

    /// The card's Overwrite for the Export Job at `path`: write its draft
    /// without comparing. `None` when no draft of `path` is held.
    pub(crate) fn overwrite_output_job_at(&mut self, path: &Path) -> Option<Task<Message>> {
        if !self.document_state.output_jobs.contains_key(path) {
            return None;
        }
        crate::diagnostics::log_info(format!(
            "Export Job {}: overwriting the file as the user chose",
            file_name(path)
        ));
        Some(self.write_job_draft_for(path, Vec::new(), true))
    }

    /// The card's Reload for the Export Job at `path`: read the file off the
    /// UI thread; the draft is replaced only once the read lands. `None`
    /// when no draft of `path` is held.
    pub(crate) fn reload_output_job_at(&mut self, path: &Path) -> Option<Task<Message>> {
        let draft = self.document_state.output_jobs.get(path)?.clone();
        if self.output_jobs().saves.contains_key(path) {
            crate::diagnostics::log_warning(format!(
                "Export Job {} is still saving; reload it once the write finishes",
                file_name(path)
            ));
            return Some(Task::none());
        }
        let reading = path.to_path_buf();
        let path = path.to_path_buf();
        let lock = self.output_jobs().file_lock.clone();
        Some(Task::perform(
            crate::app::path_op_jobs::run_blocking(move || {
                let _held = lock.hold();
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

    /// The Reload read landed. The draft becomes the file only when the
    /// read succeeded and the draft is still `draft`, with no save under
    /// way; otherwise the edits stay and the card asks again.
    pub(super) fn output_job_reloaded(
        &mut self,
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
        let unchanged = self.document_state.output_jobs.get(&path) == Some(&draft);
        if !unchanged || self.output_jobs().saves.contains_key(&path) {
            crate::diagnostics::log_warning(format!(
                "Export Job {name} was edited or saved while it reloaded; the edits were kept, \
                 nothing was reloaded"
            ));
            self.raise_output_job_disk_conflict(path, DiskDrift::Changed);
            return Task::none();
        }
        self.document_state
            .document_saves
            .set_baseline_from_read(path.clone(), hash);
        self.output_jobs_mut().auto.remember(&path, &job);
        self.document_state.mark_document_clean(&path);
        if self.has_output_job_tab(&path) {
            self.document_state.output_jobs.insert(path.clone(), job);
        } else {
            self.document_state.output_jobs.remove(&path);
        }
        crate::diagnostics::log_info(format!(
            "Export Job {name} reloaded from disk as the user chose; the unsaved edits were \
             dropped"
        ));
        Task::none()
    }
}
