//! Installing a diagram a History restore read back (`docs/DOCUMENT_IDS.md`).
//! The file was rewritten from the chosen revision on a worker; this puts
//! what it holds in the place of the diagram in memory, as opening that file
//! would, so the next save cannot write the old one back.

use std::path::Path;

use signex_types::block_diagram::ReadBlockDiagram;

use super::state::BlockDiagramEditor;
use crate::app::Signex;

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
}
