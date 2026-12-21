//! The host's side of canvas overlays: reading the installed extensions'
//! overlays of a document, keeping them with it, and emptying the layers of
//! an extension that stopped. Rules: `docs/EXTENSION_API.md`, "Canvas
//! overlays".

use std::path::Path;

use super::ExtensionId;
use super::host::ExtensionHost;
use super::points::{CanvasOverlay, DocumentKey};

impl ExtensionHost {
    /// Every installed extension's overlays on the document at `document`,
    /// in install order. `document_key` is
    /// `DocumentState::document_path_key`, asked now.
    pub(crate) fn canvas_overlays_on<'a>(
        &'a self,
        document: &'a Path,
        document_key: DocumentKey<'a>,
    ) -> impl Iterator<Item = &'a CanvasOverlay> {
        self.installed
            .iter()
            .flat_map(move |entry| entry.points.canvas_overlays.on(document, document_key))
    }

    /// The document at `from` is now at `to`: every extension's overlays on
    /// it follow.
    pub(crate) fn move_canvas_overlays(
        &mut self,
        from: &Path,
        to: &Path,
        document_key: DocumentKey<'_>,
    ) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_overlays
                .move_document(from, to, document_key);
        }
    }

    /// The document at `document` closed: every extension's overlays on it
    /// go.
    pub(crate) fn drop_canvas_overlays(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        for entry in &mut self.installed {
            entry
                .points
                .canvas_overlays
                .drop_document(document, document_key);
        }
    }

    /// The extension `id` was turned off or faulted: every overlay its
    /// layers hold and its canvas legend (#4150) go, on every document.
    /// `false` when no extension with that id is installed.
    pub fn extension_stopped(&mut self, id: &ExtensionId) -> bool {
        let Some(entry) = self.installed.iter_mut().find(|entry| entry.id == *id) else {
            return false;
        };
        entry.points.canvas_overlays.clear_every_layer();
        entry.points.canvas_legend.clear_every_document();
        true
    }
}

impl crate::app::Signex {
    /// The extension `id` was turned off or faulted: its canvas overlays and
    /// legend go from every document (`ExtensionHost::extension_stopped`).
    pub fn extension_stopped(&mut self, id: &ExtensionId) -> bool {
        extension_stopped(self, id)
    }
}

fn extension_stopped(app: &mut crate::app::Signex, id: &ExtensionId) -> bool {
    app.extensions.extension_stopped(id)
}
