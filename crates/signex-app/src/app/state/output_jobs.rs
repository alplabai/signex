//! An Export Job's held draft and the baseline its saves compare the file
//! with (#3749), as core operations of [`DocumentState`]. The app side,
//! which decides when, is `crate::app::output_job`.

use std::path::{Path, PathBuf};

use signex_types::output_job::OutputJob;

use super::DocumentState;
use crate::persist::{ContentHash, DocumentSaveJob};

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
        self.document_saves.forget_baseline(path);
        self.output_jobs
            .insert(path.to_path_buf(), OutputJob::default());
        self.mark_document_dirty(path);
    }

    /// Hand out the write of `bytes` to `path`. It is refused when the file
    /// no longer holds the baseline, unless `overwrite`: the person chose to
    /// replace an outside change.
    pub(crate) fn begin_document_save(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        overwrite: bool,
    ) -> DocumentSaveJob {
        let saves = &mut self.document_saves;
        let expected = saves.baseline(&path).filter(|_| !overwrite);
        saves.begin(path, bytes).expecting(expected)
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
