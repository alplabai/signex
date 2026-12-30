//! A Close Library that waits for the library's writes (#893, #1728): the
//! Messages lines that make it visible, and the check that finishes it.
//! Design: `docs/architecture/library-writes.md`, "Closing a library".

use std::path::Path;

use super::*;
use crate::library::access::library_parts;

impl Signex {
    /// Close the library at `root` now, or record that the close waits for
    /// its writes and say so in Messages.
    pub(super) fn close_library_or_defer(&mut self, root: &Path) {
        close_library_or_defer(self, root)
    }

    /// [`LibraryState::drop_symbol_delete_held_by`] under the pending
    /// symbol's own identity rule.
    fn drop_symbol_delete_held_by(&mut self, root: &Path) {
        drop_symbol_delete_held_by(self, root)
    }

    /// Finish every deferred close whose library has no write left. Called
    /// wherever a write turn is released (a write, a refresh, a container
    /// save, a git re-init) and on the external-edit poll tick, which also
    /// catches a turn released by a task the runtime dropped.
    pub(crate) fn close_libraries_whose_writes_are_done(&mut self) {
        close_libraries_whose_writes_are_done(self)
    }

    /// Close the Library Browser and Component Preview tabs of every
    /// library unmounted since the last update, whichever path closed it
    /// (at once or once its writes were done). Their drafts were already
    /// saved or discarded through the close prompt. A library mounted again
    /// meanwhile keeps its tabs.
    pub(crate) fn close_tabs_of_unmounted_libraries(&mut self) -> Task<Message> {
        close_tabs_of_unmounted_libraries(self)
    }

    /// The unsaved-editor check runs again when the close comes due: an
    /// editor opened or edited while the close waited is never dropped
    /// silently. A dirty one cancels the close and raises the same prompt
    /// Close Library raises.
    fn finish_deferred_close(&mut self, root: &Path) {
        finish_deferred_close(self, root)
    }
}

fn close_library_or_defer(app: &mut Signex, root: &Path) {
    app.drop_symbol_delete_held_by(root);
    let (library, drafts, asker) = library_parts(app);
    library.close_library_with_drafts(root, drafts, &asker);
    if app.library.is_closing(root) {
        crate::diagnostics::log_info(format!(
            "Close Library waits for the writes of {}; it closes once they are done.",
            app.library.library_label(root)
        ));
    }
}

fn drop_symbol_delete_held_by(app: &mut Signex, root: &Path) {
    if let Some(path) = app
        .library
        .pending_symbol_delete
        .as_ref()
        .map(|d| d.path.clone())
    {
        let fold = app.identity_fold_for(&path);
        app.library.drop_symbol_delete_held_by(root, fold);
    }
}

fn close_libraries_whose_writes_are_done(app: &mut Signex) {
    let ready = app.library.closes_ready();
    if ready.is_empty() {
        return;
    }
    for root in ready {
        app.finish_deferred_close(&root);
    }
    app.refresh_panel_ctx();
}

fn close_tabs_of_unmounted_libraries(app: &mut Signex) -> Task<Message> {
    for root in std::mem::take(&mut app.library.reopened) {
        app.drop_library_removal(&root);
    }
    let unmounted = std::mem::take(&mut app.library.unmounted);
    let mut tasks = vec![app.unregister_removed_libraries(&unmounted)];
    for root in unmounted {
        if app.library.library_at(&root).is_some() {
            continue;
        }
        app.library.forget_panel_state_of(&root);
        while let Some(idx) = app
            .document_state
            .tabs
            .iter()
            .position(|tab| tab_belongs_to_library(&tab.kind, &root))
        {
            tasks.push(app.close_tab_now(idx));
        }
    }
    Task::batch(tasks)
}

fn finish_deferred_close(app: &mut Signex, root: &Path) {
    let name = app.library.library_label(root);
    let dirty = app
        .library
        .dirty_editors_for_library(&app.document_state.row_drafts, root);
    let dirty_files = app.dirty_primitive_paths_of_library(root);
    if dirty.is_empty() && dirty_files.is_empty() {
        app.drop_symbol_delete_held_by(root);
        let (library, drafts, asker) = library_parts(app);
        library.close_library_with_drafts(root, drafts, &asker);
        crate::diagnostics::log_info(format!("Library {name} closed: its writes are done."));
        return;
    }
    app.library.cancel_close(root);
    crate::diagnostics::log_warning(format!(
        "Close Library of {name} stopped: {} editor(s) opened while it waited have unsaved edits.",
        dirty.len() + dirty_files.len()
    ));
    // Another library's prompt stays up; this close is simply cancelled
    // and the user can ask again, so a Remove from Signex waiting on it
    // is dropped too.
    if app.library.close_library_confirm.is_none() {
        app.raise_close_library_prompt(root.to_path_buf(), dirty);
    } else {
        app.drop_library_removal(root);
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
