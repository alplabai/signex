//! Autosave and Restore for a loaded project (#2141).
//!
//! A recovery copy holds the `.snxprj` bytes a save of the project would
//! write (`encode_project`), so the shared sidecar writer, cleanup and
//! recovery prompt in `autosave.rs` / `autosave_recovery.rs` apply
//! unchanged. A project is the document with no tab of its own: it is
//! offered when it loads and restored without activating anything.
//! Libraries still pending creation are not in the bytes; they are written
//! by a save and are lost with a crash.

use std::path::Path;

use signex_types::project::{ProjectData, encode_project};

use crate::app::Signex;

impl Signex {
    /// The bytes a save of the project at `path` would write. `None` when
    /// no loaded project has that path.
    pub(in crate::app) fn project_autosave_bytes(
        &self,
        path: &Path,
    ) -> Option<Result<Vec<u8>, String>> {
        let project = self
            .document_state
            .projects
            .iter()
            .find(|p| p.path == path)?;
        Some(encode_project(&project.data).map_err(|e| e.to_string()))
    }

    /// Restore a project copy as unsaved edits. Nothing is written to the
    /// real file; the project is marked modified so a save writes the copy.
    pub(in crate::app) fn restore_project_copy(&mut self, path: &Path, data: ProjectData) -> bool {
        let Some(id) = self.document_state.take_project_copy(path, data) else {
            return false;
        };
        self.document_view
            .project_tabs
            .entry(id)
            .and_modify(|tab| tab.default_drafts.clear());
        self.clear_schematic_content_caches();
        self.refresh_panel_ctx();
        true
    }
}
