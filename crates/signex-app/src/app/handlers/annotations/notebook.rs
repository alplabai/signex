//! From the Annotations panel to the notebook tab (#3187, mockup row 165):
//! New annotation writes a Note block at the tab's cursor, the empty card's
//! buttons open the tab's create and import paths, and Open in notebook
//! moves the tab to a block. The tab edits the notebook file only, so a
//! chapter's block is greyed. See `docs/NOTEBOOK_ANNOTATIONS.md`, "From the
//! panel to the notebook".

use std::sync::Arc;

use iced::Task;
use signex_notebook::{AnnotationKind, DEFAULT_NOTEBOOK_FILE, Insertion, NOTEBOOK_DIR};

use crate::app::{Message, NotebookMsg, ProjectId, Signex};
use crate::panels::annotations::{NotebookFile, NotebookReach, RowKey};

/// Whether `file` is the one notebook file the notebook tab edits
/// (`notebook/design.snxnbk`), not a chapter file. Not
/// `signex_notebook::is_notebook_file`, which asks for the extension only.
pub(super) fn is_main_notebook_file(file: &NotebookFile) -> bool {
    file.label == format!("{NOTEBOOK_DIR}/{DEFAULT_NOTEBOOK_FILE}")
}

impl Signex {
    /// The project the panel lists, if it lists one.
    fn annotations_project(&self) -> Option<ProjectId> {
        self.ui_state.annotations.target.as_ref().map(|(id, _)| *id)
    }

    /// Where the listed project's notebook tab stands: in the tab strip
    /// and holding the notebook file's text, and whether that takes edits.
    pub(crate) fn notebook_reach(&self) -> NotebookReach {
        let Some(id) = self.annotations_project() else {
            return NotebookReach::NotOpen;
        };
        if self.notebook_tab_index(id).is_none() {
            return NotebookReach::NotOpen;
        }
        let Some((doc, tab)) = self.notebook_parts(id) else {
            return NotebookReach::NotOpen;
        };
        if tab.text.is_none() || doc.body.is_none() {
            NotebookReach::NotOpen
        } else if doc.is_read_only() {
            NotebookReach::ReadOnly
        } else {
            NotebookReach::Editable
        }
    }

    /// Keep the panel's view of the notebook tab current; the rest of the
    /// view is kept as it is. Runs after every message.
    pub(super) fn sync_annotations_notebook_reach(&mut self) {
        let reach = self.notebook_reach();
        let held = &self.document_view.panel_ctx.annotations;
        if held.notebook == reach {
            return;
        }
        let mut view = (**held).clone();
        view.notebook = reach;
        self.document_view.panel_ctx.annotations = Arc::new(view);
    }

    /// New annotation (+): one Note block at the notebook tab's cursor, as
    /// the tab's own Block ▸ Note writes it: one edit, the file marked
    /// unsaved, nothing written before Save. The tab comes to the front.
    pub(super) fn insert_note_annotation(&mut self) -> Task<Message> {
        let Some(id) = self.annotations_project() else {
            return Task::none();
        };
        if self.notebook_reach() != NotebookReach::Editable {
            return Task::none();
        }
        let inserted = self.dispatch_notebook_message(NotebookMsg::InsertPressed {
            project_id: id,
            insertion: Insertion::Block(AnnotationKind::Note),
        });
        let shown =
            self.dispatch_notebook_message(NotebookMsg::OpenRequested { project: Some(id) });
        Task::batch([inserted, shown])
    }

    /// The empty card's New Notebook (the tab opens on its templates) or
    /// Import .typ… (the tab opens, and its import picker once the tab is
    /// on its empty state).
    pub(super) fn open_notebook_from_panel(&mut self, import: bool) -> Task<Message> {
        let Some(id) = self.annotations_project() else {
            return Task::none();
        };
        let open = self.dispatch_notebook_message(NotebookMsg::OpenRequested { project: Some(id) });
        if !import {
            return open;
        }
        let pick = self.import_into_notebook(id);
        Task::batch([open, pick])
    }

    /// Open in notebook: the notebook tab comes to the front with its
    /// cursor on the block's line. Only a block of the notebook file, while
    /// the tab shows it: a chapter's block is greyed (Caner, 2026-11-27);
    /// greyed while no tab shows the file is an implementation choice
    /// pending review (docs/DECISIONS.md, #3187).
    pub(super) fn open_row_in_notebook(&mut self, key: &RowKey) -> Task<Message> {
        if self.notebook_reach() == NotebookReach::NotOpen {
            return Task::none();
        }
        let in_notebook_file = self
            .ui_state
            .annotations
            .scan
            .as_deref()
            .and_then(|scan| scan.files.iter().find(|file| file.path == key.file))
            .is_some_and(is_main_notebook_file);
        if !in_notebook_file {
            return Task::none();
        }
        self.open_notebook_at(DEFAULT_NOTEBOOK_FILE, key.line)
    }
}
