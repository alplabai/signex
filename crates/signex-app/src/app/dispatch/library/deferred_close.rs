//! A Close Library that waits for the library's writes (#893, #1728): the
//! Messages lines that make it visible, and the check that finishes it.
//! Design: `docs/architecture/library-writes.md`, "Closing a library".

use std::path::Path;

use super::*;

impl Signex {
    /// Close the library at `root` now, or record that the close waits for
    /// its writes and say so in Messages.
    pub(super) fn close_library_or_defer(&mut self, root: &Path) {
        self.drop_symbol_delete_held_by(root);
        self.library
            .close_library_with_drafts(root, &mut self.document_state.row_drafts);
        if self.library.is_closing(root) {
            crate::diagnostics::log_info(format!(
                "Close Library waits for the writes of {}; it closes once they are done.",
                self.library.library_label(root)
            ));
        }
    }

    /// [`LibraryState::drop_symbol_delete_held_by`] under the pending
    /// symbol's own identity rule.
    fn drop_symbol_delete_held_by(&mut self, root: &Path) {
        if let Some(path) = self
            .library
            .pending_symbol_delete
            .as_ref()
            .map(|d| d.path.clone())
        {
            let fold = self.identity_fold_for(&path);
            self.library.drop_symbol_delete_held_by(root, fold);
        }
    }

    /// Finish every deferred close whose library has no write left. Called
    /// wherever a write turn is released (a write, a refresh, a container
    /// save, a git re-init) and on the external-edit poll tick, which also
    /// catches a turn released by a task the runtime dropped.
    pub(crate) fn close_libraries_whose_writes_are_done(&mut self) {
        let ready = self.library.closes_ready();
        if ready.is_empty() {
            return;
        }
        for root in ready {
            self.finish_deferred_close(&root);
        }
        self.refresh_panel_ctx();
    }

    /// Close the Library Browser and Component Preview tabs of every
    /// library unmounted since the last update, whichever path closed it
    /// (at once or once its writes were done). Their drafts were already
    /// saved or discarded through the close prompt. A library mounted again
    /// meanwhile keeps its tabs.
    pub(crate) fn close_tabs_of_unmounted_libraries(&mut self) -> Task<Message> {
        for root in std::mem::take(&mut self.library.reopened) {
            self.drop_library_removal(&root);
        }
        let unmounted = std::mem::take(&mut self.library.unmounted);
        let mut tasks = vec![self.unregister_removed_libraries(&unmounted)];
        for root in unmounted {
            if self.library.library_at(&root).is_some() {
                continue;
            }
            self.library.forget_panel_state_of(&root);
            while let Some(idx) = self
                .document_state
                .tabs
                .iter()
                .position(|tab| tab_belongs_to_library(&tab.kind, &root))
            {
                tasks.push(self.close_tab_now(idx));
            }
        }
        Task::batch(tasks)
    }

    /// The unsaved-editor check runs again when the close comes due: an
    /// editor opened or edited while the close waited is never dropped
    /// silently. A dirty one cancels the close and raises the same prompt
    /// Close Library raises.
    fn finish_deferred_close(&mut self, root: &Path) {
        let name = self.library.library_label(root);
        let dirty = self
            .library
            .dirty_editors_for_library(&self.document_state.row_drafts, root);
        let dirty_files = self.dirty_primitive_paths_of_library(root);
        if dirty.is_empty() && dirty_files.is_empty() {
            self.drop_symbol_delete_held_by(root);
            self.library
                .close_library_with_drafts(root, &mut self.document_state.row_drafts);
            crate::diagnostics::log_info(format!("Library {name} closed: its writes are done."));
            return;
        }
        self.library.cancel_close(root);
        crate::diagnostics::log_warning(format!(
            "Close Library of {name} stopped: {} editor(s) opened while it waited have unsaved edits.",
            dirty.len() + dirty_files.len()
        ));
        // Another library's prompt stays up; this close is simply cancelled
        // and the user can ask again, so a Remove from Signex waiting on it
        // is dropped too.
        if self.library.close_library_confirm.is_none() {
            self.raise_close_library_prompt(root.to_path_buf(), dirty);
        } else {
            self.drop_library_removal(root);
        }
    }
}

/// Whether a tab of `kind` shows the library at `root`: its browser, or a
/// Component Preview of one of its rows.
fn tab_belongs_to_library(kind: &crate::app::TabKind, root: &Path) -> bool {
    match kind {
        crate::app::TabKind::LibraryBrowser(path) => path == root,
        crate::app::TabKind::ComponentEditor(preview) => preview.library_path == root,
        _ => false,
    }
}
