//! A save of a Design Notebook file through the document store
//! (`handlers/document_files/page_save.rs`): what it writes and may replace,
//! and what it leaves in the document state.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::generate::GeneratedNotebook;
use signex_notebook::{
    DesignIndex, NotebookFileError, NotebookLoad, references, resolve_references,
};

use super::{DocumentState, ProjectId};
use crate::persist::{ContentHash, DocumentSaveJob, QueuedAfter, SeenVersion};

/// What a page's write expects to find at its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageExpect {
    /// Nothing: a file found there is kept.
    New,
    /// These bytes, last read or saved, or a file that is gone: it is
    /// written again.
    AsRead(ContentHash),
    /// These bytes and nothing else: a file that is gone is a change too.
    Exactly(ContentHash),
    /// What the File Changed on Disk card showed and the person chose to
    /// replace.
    Shown(SeenVersion),
    /// Whatever a read right before the write finds.
    Found,
}

/// What a page save writes, and what it may replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PagePlan {
    pub(crate) text: String,
    pub(crate) expect: PageExpect,
}

/// The document a page save that waited is begun again for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldPage {
    Notebook,
    Report,
}

/// What Save on a design report tab does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReportTabSave {
    /// The held report is written here.
    Held(PathBuf),
    /// Nothing is held: the report is in its file.
    AlreadySaved,
}

/// Where a held notebook's file is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotebookPlace {
    pub(crate) path: PathBuf,
    /// Its project folder moved since the notebook last had its path.
    pub(crate) has_moved: bool,
}

impl DocumentState {
    /// Follow a project folder that moved: `id`'s notebook and its dirty
    /// mark take the path the project puts it at now, so a save never writes
    /// into the old folder. `None` when the project or the notebook is
    /// closed.
    pub(crate) fn follow_notebook_folder(&mut self, id: ProjectId) -> Option<NotebookPlace> {
        let path = self.notebook_path_of(id)?;
        let doc = self.notebooks.get_mut(&id)?;
        let has_moved = doc.path != path;
        if has_moved {
            let old = std::mem::replace(&mut doc.path, path.clone());
            self.rekey_document_dirty(&old, &path);
        }
        Some(NotebookPlace { path, has_moved })
    }

    /// Before a save, the header of `id`'s notebook keeps the id of every
    /// reference found in `design`, the project's last notebook read
    /// (mockup row 196). With no design read, nothing changes.
    pub(crate) fn store_notebook_reference_ids(&mut self, id: ProjectId, design: &DesignIndex) {
        if design.parts().is_empty() && design.nets().is_empty() {
            return;
        }
        let Some(doc) = self.notebooks.get_mut(&id) else {
            return;
        };
        let (Some(body), Some(file)) = (&doc.body, &mut doc.file) else {
            return;
        };
        let report = resolve_references(&references(body), &file.header, design);
        let _changed = report.store_ids(&mut file.header);
    }

    /// The save of `id`'s notebook to `path`, or why there is none: one save
    /// runs at a time, and a file a newer Signex wrote is refused. It expects
    /// the file as it was read or saved; the first save of a new notebook
    /// expects none; `replaces_shown` (Overwrite on the File Changed on Disk
    /// card) replaces what the card showed.
    pub(crate) fn plan_notebook_save(
        &mut self,
        id: ProjectId,
        path: &Path,
        replaces_shown: bool,
    ) -> Result<PagePlan, String> {
        let shown = (replaces_shown)
            .then(|| self.document_saves.seen_version(path))
            .flatten();
        let doc = (self.notebooks.get_mut(&id))
            .ok_or_else(|| "the notebook is no longer open".to_string())?;
        if doc.saving {
            return Err("a save of the notebook is already running".to_string());
        }
        let text = match doc.written_text() {
            Some(Ok(text)) => text,
            Some(Err(error)) => {
                let why = error.to_string();
                doc.save_error = Some(why.clone());
                return Err(why);
            }
            None => return Err(format!("{} has no text to save", path.display())),
        };
        let expect = match (shown, &doc.disk_text) {
            (Some(shown), _) => PageExpect::Shown(shown),
            (None, Some(was)) => PageExpect::AsRead(ContentHash::of(was.as_bytes())),
            (None, None) => PageExpect::New,
        };
        Ok(PagePlan { text, expect })
    }

    /// The save of the report held at `path`, and its project: it replaces
    /// the report made before, whatever that is.
    pub(crate) fn plan_report_save(&self, path: &Path) -> Option<(ProjectId, PagePlan)> {
        let id = self.generated_report_at(path)?;
        let text = self.generated_reports.get(&id)?.text.clone();
        let expect = PageExpect::Found;
        Some((id, PagePlan { text, expect }))
    }

    /// What is held at `path` for a page save that waited and is asked
    /// again. `None` when it was closed meanwhile, or asked twice while it
    /// waited: the other one runs.
    pub(crate) fn page_to_save_again(&self, path: &Path) -> Option<HeldPage> {
        if self.document_saves.is_store_writing(path) {
            return None;
        }
        if self.notebook_at_path(path).is_some() {
            return Some(HeldPage::Notebook);
        }
        (self.generated_report_at(path)).map(|_| HeldPage::Report)
    }

    /// The notebook to read again, and from where, when the file at `path`
    /// changed: a clean one, so Save never writes the old text over the new
    /// file (#3019). Not while it is being saved or read.
    pub(crate) fn notebook_to_read_again(&self, path: &Path) -> Option<(ProjectId, PathBuf)> {
        let id = self.notebook_at_path(path)?;
        let doc = self.notebooks.get(&id)?;
        let is_busy = doc.is_unsaved() || doc.saving || doc.load == NotebookLoad::Reading;
        (!is_busy).then(|| (id, doc.path.clone()))
    }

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

    /// Where `id`'s design report tab saves, which is the tab's path.
    pub(crate) fn report_tab_path(&self, id: ProjectId) -> Option<PathBuf> {
        let project = self.project_by_id(id)?;
        Some(
            project
                .dir()
                .join(signex_notebook::generate::generated_path()),
        )
    }

    /// The index of `id`'s design report tab, if it is open.
    pub(crate) fn report_tab_index(&self, id: ProjectId) -> Option<usize> {
        (self.tabs.iter()).position(|tab| tab.kind.as_design_report() == Some(id))
    }

    /// Whether `id` holds a report that is not saved: closing its tab by hand
    /// asks first.
    pub(crate) fn is_report_unsaved(&self, id: ProjectId) -> bool {
        self.generated_reports.contains_key(&id)
    }

    /// What Save on `id`'s design report tab writes. `None` once the project
    /// is closed.
    pub(crate) fn report_tab_save(&self, id: ProjectId) -> Option<ReportTabSave> {
        let path = self.report_tab_path(id)?;
        Some(if self.generated_report_at(&path) == Some(id) {
            ReportTabSave::Held(path)
        } else {
            ReportTabSave::AlreadySaved
        })
    }

    /// Take the design report tab at `idx` off the strip; its project. A
    /// report still held stays for Save All and the close and quit prompts,
    /// as any closed document with unsaved work does.
    pub(crate) fn take_report_tab(&mut self, idx: usize) -> Option<ProjectId> {
        let id = self.tabs.get(idx)?.kind.as_design_report()?;
        self.take_tab(idx);
        Some(id)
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

    /// Hold `report` for the project at `project`, unsaved: its path joins
    /// the dirty set. The project it is held for, if it is open.
    pub(crate) fn hold_generated_report(
        &mut self,
        project: &Path,
        report: GeneratedNotebook,
    ) -> Option<ProjectId> {
        let open = self.projects.iter().find(|open| open.path == project);
        let id = open?.id;
        self.generated_reports.insert(id, report);
        if let Some(path) = self.generated_report_path(id) {
            self.mark_document_dirty(&path);
        }
        Some(id)
    }

    /// `id`'s report was not saved: Save All names `why`. Nothing once the
    /// report is no longer held.
    pub(crate) fn note_report_not_saved(&mut self, id: ProjectId, why: &str) {
        if let Some(path) = self.generated_report_path(id) {
            self.document_saves.record_failure(path, why.to_string());
        }
    }

    /// `id`'s report was written as `text`: it is no longer held, unless a
    /// newer run replaced it meanwhile.
    pub(crate) fn report_written(&mut self, id: ProjectId, text: &str) {
        let Some(path) = self.generated_report_path(id) else {
            return;
        };
        let held = self.generated_reports.get(&id);
        if held.is_some_and(|held| held.text == text) {
            self.generated_reports.remove(&id);
            // A save that landed: no change (ADR-0008 D7).
            self.clear_saved_document_dirty(&path);
        }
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

#[cfg(test)]
#[path = "page_saves_tests.rs"]
mod tests;
