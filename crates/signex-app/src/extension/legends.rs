//! The host's side of canvas legends (#4150): reading the installed
//! extensions' legends of a document and keeping them with it. An extension
//! that stops loses its legend in `ExtensionHost::extension_stopped`
//! (`overlays.rs`). Rules: `docs/EXTENSION_API.md`, "Canvas legend".

use std::path::Path;

use super::host::ExtensionHost;
use super::points::{CanvasLegend, DocumentKey};

impl ExtensionHost {
    /// Every installed extension's legend on the document at `document`, in
    /// install order. `document_key` is `DocumentState::document_path_key`,
    /// asked now.
    pub(crate) fn canvas_legends_on<'a>(
        &'a self,
        document: &'a Path,
        document_key: DocumentKey<'a>,
    ) -> impl Iterator<Item = &'a CanvasLegend> {
        self.installed
            .iter()
            .filter_map(move |entry| entry.points.canvas_legend.on(document, document_key))
    }

    /// The document at `from` is now at `to`: every extension's legend on
    /// it follows.
    pub(crate) fn move_canvas_legends(
        &mut self,
        from: &Path,
        to: &Path,
        document_key: DocumentKey<'_>,
    ) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_legend
                .move_document(from, to, document_key);
        }
    }

    /// The document at `document` closed: every extension's legend on it
    /// goes.
    pub(crate) fn drop_canvas_legends(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_legend
                .drop_document(document, document_key);
        }
    }
}
