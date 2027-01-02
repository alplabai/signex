//! Installing a diagram a History restore read back (`docs/DOCUMENT_IDS.md`),
//! or one from a recovery copy. For History the file was rewritten from the
//! chosen revision on a worker; this puts what it holds in the place of the
//! diagram in memory, as opening that file would, so the next save cannot
//! write the old one back.

use std::path::Path;

use iced::Task;
use signex_types::block_diagram::ReadBlockDiagram;

use super::state::BlockDiagramEditor;
use crate::app::handlers::document_files::SaveExpect;
use crate::app::{Message, Signex};

impl Signex {
    /// Hold `read` as the diagram at `path`: clean, with a new history, and
    /// its tab's view pruned of what it no longer has. A restored id that
    /// another open diagram holds is repaired as on open (not an edit).
    pub(crate) fn install_restored_block_diagram(&mut self, path: &Path, read: ReadBlockDiagram) {
        let editor = BlockDiagramEditor::opened(read);
        let view = super::view_of(&mut self.document_view.block_diagrams, path);
        view.prune(&editor.diagram);
        view.review = None;
        self.document_state.replace_block_diagram(path, editor);
        self.reconcile_document_ids();
    }

    /// Put a recovery copy in the open diagram at `path`, unsaved (#4512).
    /// Nothing is written. The view lets go of what the copy does not have.
    pub(crate) fn restore_block_diagram_copy(&mut self, path: &Path, copy: ReadBlockDiagram) {
        restore_block_diagram_copy(self, path, copy)
    }

    /// The File Changed on Disk card's Overwrite for the diagram at `path`:
    /// a save over exactly the version the card was about. `None` when no
    /// diagram of `path` is held.
    pub(crate) fn overwrite_block_diagram_at(&mut self, path: &Path) -> Option<Task<Message>> {
        overwrite_block_diagram_at(self, path)
    }
}

fn restore_block_diagram_copy(app: &mut Signex, path: &Path, copy: ReadBlockDiagram) {
    let view = super::view_of(&mut app.document_view.block_diagrams, path);
    view.prune(&copy.diagram);
    view.review = None;
    app.document_state.take_block_diagram_copy(path, copy);
    app.refresh_panel_ctx();
}

fn overwrite_block_diagram_at(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let docs = &app.document_state;
    if !docs.block_diagrams.editors.contains_key(path) {
        return None;
    }
    let seen = docs.document_saves.seen_version(path);
    let expect = seen.map_or(SaveExpect::Recorded, SaveExpect::Seen);
    let asked_by = app.command_subject();
    let begun = super::io::begin_block_diagram_write(app, path, asked_by, None, expect);
    Some(begun.unwrap_or_else(|refusal| {
        app.report_save_failure("Save failed", &refusal.into_save_error());
        Task::none()
    }))
}
