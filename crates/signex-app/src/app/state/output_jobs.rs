//! An Export Job's held draft and the baseline its saves compare the file
//! with (#3749), as core operations of [`DocumentState`]. The app side,
//! which decides when, is `crate::app::output_job`.

use std::path::{Path, PathBuf};

use signex_types::output_job::OutputJob;

use super::DocumentState;
use crate::persist::ContentHash;

impl DocumentState {
    /// Hold `job` as the draft of `path`, or drop the draft with `None`.
    pub(crate) fn set_output_job(&mut self, path: PathBuf, job: Option<OutputJob>) {
        match job {
            Some(job) => {
                self.output_jobs.insert(path, job);
            }
            None => {
                self.output_jobs.remove(&path);
            }
        }
    }

    /// A read of `path` took `hash`: its saves compare the file with it.
    pub(crate) fn set_save_baseline_from_read(&mut self, path: PathBuf, hash: ContentHash) {
        self.document_saves.set_baseline_from_read(path, hash);
    }

    /// The read of `path` for its tab landed: `job` is held as its draft
    /// and `hash`, what the read took, is the baseline of its saves.
    pub(crate) fn install_read_output_job(
        &mut self,
        path: PathBuf,
        job: OutputJob,
        hash: ContentHash,
    ) {
        self.document_saves
            .set_baseline_from_read(path.clone(), hash);
        self.output_jobs.insert(path, job);
    }

    /// A new, empty draft at `path`, unsaved. No file was read for it, so
    /// an earlier job's baseline there is not its own.
    pub(crate) fn start_output_job_draft(&mut self, path: &Path) {
        self.document_saves.forget_disk_records(path);
        self.output_jobs
            .insert(path.to_path_buf(), OutputJob::default());
        self.mark_document_dirty(path);
    }

    /// A recovery copy takes the place of the draft held at `path`, unsaved.
    /// The baseline of its saves stays the file's, and the history holds the
    /// runs of both.
    pub(crate) fn take_output_job_copy(&mut self, path: &Path, mut job: OutputJob) {
        if let Some(held) = self.output_jobs.get(path) {
            job.merge_history(&held.history);
        }
        self.set_output_job(path.to_path_buf(), Some(job));
        self.mark_document_dirty(path);
    }

    /// The completion of a write to `path` was handled.
    pub(crate) fn finish_document_save(&mut self, path: &Path) {
        self.document_saves.finish(path);
    }

    /// A write of this process landed: `hash` is what `path` holds now.
    pub(crate) fn set_save_baseline(&mut self, path: PathBuf, hash: ContentHash) {
        self.document_saves.set_baseline(path, hash);
    }

    /// The app's own write turned the file at `path` from `before` into
    /// `after`: `after` becomes the baseline only when the baseline was
    /// `before`, so a write over an outside change keeps the next save's
    /// refusal. Whether the baseline moved.
    pub(crate) fn advance_save_baseline(
        &mut self,
        path: &Path,
        before: ContentHash,
        after: ContentHash,
    ) -> bool {
        if self.document_saves.baseline(path) != Some(before) {
            return false;
        }
        self.document_saves.set_baseline(path.to_path_buf(), after);
        true
    }
}
