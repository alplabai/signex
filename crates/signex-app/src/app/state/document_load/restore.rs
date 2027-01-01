//! A recovery copy restored over the open document.

use std::path::Path;

use crate::app::state::DocumentState;
use crate::app::state::document_kinds::recovery_kinds;
use crate::autosave::RestoredDocument;

impl DocumentState {
    /// A recovery copy brings back content, not identity: the restored
    /// document keeps the id the open one holds (#2172), so the copy's own
    /// id (the file's, as autosave last saw it) never reaches a second
    /// document or goes unreported. Reads the open document, so it runs
    /// before the copy is installed.
    pub(crate) fn keep_live_document_id(&self, path: &Path, restored: &mut RestoredDocument) {
        for kind in recovery_kinds() {
            kind.keep_live_id(self, path, restored);
        }
    }
}
