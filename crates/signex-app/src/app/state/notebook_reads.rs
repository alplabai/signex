//! What a read, a reload, a change on disk or a save that ended leaves in a
//! Design Notebook (ADR-0006), as core operations of [`DocumentState`]. What
//! a save writes is `page_saves.rs`; which recovery copy a read looks for is
//! `recovery_landing.rs`.
//!
//! The app side, which reads, parses, shows the text and asks the person, is
//! `notebook_tab/open.rs`, `notebook_tab/disk.rs` and `notebook_tab/save.rs`.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::{NotebookDocument, NotebookFileError, NotebookLoad, NotebookSources};

use super::{DocumentState, ProjectId};
use crate::persist::ContentHash;

/// What the read of a notebook's file found.
#[derive(Debug)]
pub(crate) enum NotebookFound {
    /// The file could not be read, and why.
    Unreadable(String),
    /// There is no file yet.
    NoFile(NotebookSources),
    /// The file's text, opened. `fault`: why it is no notebook.
    File {
        notebook: Box<NotebookDocument>,
        fault: Option<NotebookFileError>,
    },
}

impl NotebookFound {
    /// Why it cannot take the place of unsaved text.
    fn reload_refusal(&self) -> Option<String> {
        match self {
            Self::Unreadable(why) => Some(why.clone()),
            Self::NoFile(_) => Some("the file is no longer on disk".to_string()),
            Self::File { fault, .. } => (fault.as_ref())
                .map(|error| format!("the file does not open as a notebook ({error})")),
        }
    }
}

/// What became of a read that landed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotebookLanded {
    /// Nothing waits for it: a template or an import filled the notebook
    /// meanwhile, or its project closed.
    Dropped,
    /// The file could not be read or opened, and why. Nothing is edited, so
    /// nothing can overwrite it.
    Unread(String),
    /// There is no file: the tab is empty.
    Missing,
    /// The notebook holds the file's text.
    Shown,
}

/// What a Reload from disk did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotebookReload {
    /// The notebook closed meanwhile.
    Closed,
    /// The text stays, unsaved, and why.
    Kept { path: PathBuf, why: String },
    /// The notebook holds the file's text; what was typed is gone.
    Replaced { path: PathBuf },
}

/// What a poll of a notebook's file asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotebookChange {
    /// Nothing: a save, a read or a branch switch owns the file's state, the
    /// person was told of this very change, or a later tick asks.
    Ignored,
    /// The file is as the notebook knows it.
    Unchanged,
    /// The notebook is saved: the file is read again.
    ReadAgain(PathBuf),
    /// The notebook has unsaved text: the person is asked about this version
    /// of the file.
    Ask { path: PathBuf, found: ContentHash },
}

/// What a save that ended left.
#[derive(Debug, PartialEq)]
pub(crate) enum NotebookSaveEnd {
    /// The file holds the text. `fault`: it does not read back.
    Written {
        path: PathBuf,
        fault: Option<NotebookFileError>,
    },
    /// The text stays unsaved, and why.
    NotWritten { path: PathBuf, why: String },
}

impl DocumentState {
    /// `id`'s notebook at `path` is being read: a fresh document marked as
    /// reading. Text it held is dropped now and replaced by the file's when
    /// the read lands (a reload, or a read again after another program or a
    /// branch switch wrote the file): two changes (ADR-0008 D7); a first read
    /// is an open, and moves nothing.
    pub(crate) fn begin_notebook_read(&mut self, id: ProjectId, path: &Path) {
        let held = self.notebooks.get(&id).and_then(|doc| doc.body.as_ref());
        let is_over_held = held.is_some();
        self.note_read_started(path, is_over_held);
        let reading = NotebookDocument::reading(path.to_path_buf());
        self.notebooks.insert(id, reading);
    }

    /// The path of `id`'s notebook while it waits for the read of its file.
    pub(crate) fn notebook_being_read(&self, id: ProjectId) -> Option<PathBuf> {
        let doc = self.notebooks.get(&id)?;
        (doc.load == NotebookLoad::Reading).then(|| doc.path.clone())
    }

    /// The read of `id`'s notebook found `found`. A template or an import
    /// since the read started wins over it. An earlier run's recovery copy is
    /// looked for once the notebook can take one.
    pub(crate) fn land_notebook_read(
        &mut self,
        id: ProjectId,
        found: NotebookFound,
    ) -> NotebookLanded {
        let Some(path) = self.notebook_being_read(id) else {
            return NotebookLanded::Dropped;
        };
        self.note_read_landed(&path);
        let mut read = NotebookDocument::reading(path);
        let landed = match found {
            NotebookFound::Unreadable(why) => NotebookLanded::Unread(why),
            NotebookFound::NoFile(sources) => {
                read.sources = sources;
                read.load = NotebookLoad::Missing;
                NotebookLanded::Missing
            }
            NotebookFound::File { notebook, fault } => {
                // The folder may have been renamed while the file was read.
                let path = std::mem::replace(&mut read, *notebook).path;
                let why = fault.map(|error| format!("{}: {error}", path.display()));
                read.path = path;
                why.map_or(NotebookLanded::Shown, NotebookLanded::Unread)
            }
        };
        if let NotebookLanded::Unread(why) = &landed {
            read.load = NotebookLoad::Failed(why.clone());
        }
        self.notebooks.insert(id, read);
        self.owe_notebook_check(id);
        landed
    }

    /// The person chose Reload from disk while `id`'s notebook held `body`,
    /// and the read found `found`. It replaces the unsaved text only when the
    /// file opens as a notebook and nothing was typed or saved since.
    pub(crate) fn reload_notebook(
        &mut self,
        id: ProjectId,
        body: Option<&str>,
        found: NotebookFound,
    ) -> NotebookReload {
        let Some(doc) = self.notebooks.get(&id) else {
            return NotebookReload::Closed;
        };
        let path = doc.path.clone();
        let is_edited = doc.saving || doc.body.as_deref() != body;
        let refusal = if is_edited {
            Some("it was edited or saved while the file was read".to_string())
        } else {
            found.reload_refusal()
        };
        if let Some(why) = refusal {
            return NotebookReload::Kept { path, why };
        }
        self.begin_notebook_read(id, &path);
        self.clear_document_dirty(&path);
        self.land_notebook_read(id, found);
        NotebookReload::Replaced { path }
    }

    /// A poll read `id`'s file, which held `expected` when the poll began and
    /// `changed` if that is something else now. `reported` is the change the
    /// person was told of last. `can_ask`: a card can be shown now.
    pub(crate) fn notebook_change_found(
        &mut self,
        id: ProjectId,
        expected: ContentHash,
        changed: Option<ContentHash>,
        reported: Option<ContentHash>,
        can_ask: bool,
    ) -> NotebookChange {
        let Some(doc) = self.notebooks.get(&id) else {
            return NotebookChange::Ignored;
        };
        let known = (doc.disk_text.as_deref()).map(|text| ContentHash::of(text.as_bytes()));
        let is_current = doc.load == NotebookLoad::Open && !doc.saving && known == Some(expected);
        if !is_current || self.branch_switch.is_some() {
            return NotebookChange::Ignored;
        }
        let Some(found) = changed else {
            return NotebookChange::Unchanged;
        };
        let path = doc.path.clone();
        if self.document_saves.lost_store_write(&path) == Some(found) {
            // This process's own save, its answer lost: the next save settles it.
            return NotebookChange::Ignored;
        }
        if !doc.is_unsaved() {
            return NotebookChange::ReadAgain(path);
        }
        if reported == Some(found) || !can_ask {
            return NotebookChange::Ignored;
        }
        // What the card shows is what its Overwrite may replace.
        self.note_page_seen(&path, Some(found));
        NotebookChange::Ask { path, found }
    }

    /// The save of `written` for `id`'s notebook ended at `now`. The text is
    /// saved when it is still what was written; an edit made while the write
    /// ran stays unsaved, and its path dirty. `None` once the notebook closed.
    pub(crate) fn notebook_save_ended(
        &mut self,
        id: ProjectId,
        written: &str,
        result: Result<(), String>,
        now: SystemTime,
    ) -> Option<NotebookSaveEnd> {
        let doc = self.notebooks.get_mut(&id)?;
        doc.saving = false;
        let path = doc.path.clone();
        if let Err(why) = result {
            doc.save_error = Some(why.clone());
            return Some(NotebookSaveEnd::NotWritten { path, why });
        }
        let fault = doc.mark_written(written, now).err();
        if doc.is_unsaved() {
            // Typed while it was written: still dirty, and no change now.
            self.hold_document_dirty(&path);
        } else {
            self.clear_saved_document_dirty(&path);
        }
        Some(NotebookSaveEnd::Written { path, fault })
    }
}

#[cfg(test)]
#[path = "notebook_reads_tests.rs"]
mod tests;
