//! What a save of a Design Notebook file through the document store
//! (`handlers/document_files/page_save.rs`) leaves in the document state.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::NotebookFileError;

use super::{DocumentState, ProjectId};
use crate::persist::{ContentHash, DocumentSaveJob, QueuedAfter, SeenVersion};

impl DocumentState {
    /// The notebook file of project `id`.
    pub(crate) fn notebook_path_of(&self, id: ProjectId) -> Option<PathBuf> {
        let project = self.project_by_id(id)?;
        Some(signex_notebook::notebook_path(project.dir()))
    }

    /// The project whose notebook file is `path`, if its notebook is held:
    /// the path it was opened at, or where its project puts it now.
    pub(crate) fn notebook_at_path(&self, path: &Path) -> Option<ProjectId> {
        let is_at = |id| self.notebook_path_of(id).is_some_and(|now| now == path);
        let mut held = self.notebooks.iter();
        held.find(|(id, notebook)| notebook.path == path || is_at(**id))
            .map(|(id, _)| *id)
    }

    /// Where `id`'s held report is written.
    pub(crate) fn generated_report_path(&self, id: ProjectId) -> Option<PathBuf> {
        let report = self.generated_reports.get(&id)?;
        let project = self.project_by_id(id)?;
        Some(project.dir().join(&report.path))
    }

    /// The project whose held report is written at `path`.
    pub(crate) fn generated_report_at(&self, path: &Path) -> Option<ProjectId> {
        let is_at = |id| (self.generated_report_path(id)).is_some_and(|at| at == path);
        let mut held = self.generated_reports.keys().copied();
        held.find(|id| is_at(*id))
    }

    /// Begin the store write of `bytes` to `path`, made from the file as
    /// `recorded`.
    pub(crate) fn begin_page_write(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        recorded: Option<ContentHash>,
    ) -> DocumentSaveJob {
        let saves = &mut self.document_saves;
        // `recorded` is newer than what an earlier save put there: the
        // notebook is read again by itself.
        saves.forget_own_write_hashes(path);
        saves.store_write_started(path);
        saves.begin(path.to_path_buf(), bytes).expecting(recorded)
    }

    /// The store write of `path` ended: `lost` holds the hash it carried
    /// when its answer was lost, `seen` what was found instead of the
    /// expected version. What waited behind it.
    pub(crate) fn end_page_write(
        &mut self,
        path: &Path,
        is_written: bool,
        lost: Option<ContentHash>,
        seen: Option<SeenVersion>,
    ) -> QueuedAfter {
        let saves = &mut self.document_saves;
        saves.finish(path);
        if let Some(seen) = seen {
            saves.note_seen_version(path, seen);
        }
        let after = saves.store_write_ended(path, lost);
        // "Not answered yet" is over, whatever the answer.
        saves.clear_failure(path);
        if is_written {
            saves.store_write_verified(path);
        }
        after
    }

    /// The File Changed on Disk card came up for `path`, which holds `seen`.
    pub(crate) fn note_page_seen(&mut self, path: &Path, seen: SeenVersion) {
        self.document_saves.note_seen_version(path, seen);
    }

    /// `id`'s report was not saved to `path`: Save All names `why`.
    pub(crate) fn note_report_not_saved(&mut self, path: &Path, why: &str) {
        self.document_saves
            .record_failure(path.to_path_buf(), why.to_string());
    }

    /// A save of `id`'s notebook runs from now on.
    pub(crate) fn note_notebook_saving(&mut self, id: ProjectId) {
        if let Some(doc) = self.notebooks.get_mut(&id) {
            doc.saving = true;
            doc.save_error = None;
        }
    }

    /// The save of `id`'s notebook was refused before it began.
    pub(crate) fn note_notebook_not_saved(&mut self, id: ProjectId, why: String) {
        if let Some(doc) = self.notebooks.get_mut(&id) {
            doc.save_error = Some(why);
        }
    }

    /// The save of `id`'s notebook was lost: whether its file holds `text`
    /// is not known.
    pub(crate) fn note_notebook_save_lost(&mut self, id: ProjectId, text: String) {
        if let Some(doc) = self.notebooks.get_mut(&id) {
            doc.lost_text = Some(text);
        }
    }

    /// A lost save of `id`'s notebook which the read after it found in the
    /// file at `path`: the file holds that text, so the next save expects
    /// it. Nothing while that read is still to be made.
    pub(crate) fn settle_lost_notebook_save(
        &mut self,
        id: ProjectId,
        path: &Path,
        now: SystemTime,
    ) -> Result<(), NotebookFileError> {
        if self.document_saves.lost_store_write(path).is_some() {
            return Ok(());
        }
        let on_disk = self.document_saves.baseline(path);
        let Some(doc) = self.notebooks.get_mut(&id) else {
            return Ok(());
        };
        match doc.lost_text.take() {
            Some(lost) if on_disk == Some(ContentHash::of(lost.as_bytes())) => {
                doc.mark_written(&lost, now)
            }
            _ => Ok(()),
        }
    }
}
