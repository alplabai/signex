//! Show History on a Projects tree leaf (mockup row 20): open the file, then
//! show the History panel filtered to it once the panel follows that file.

use super::*;

impl Signex {
    /// Show History on the leaf at `path`. A missing child sheet gets only
    /// its Create Sheet offer. A file read on a worker gets the panel when
    /// the read lands ([`Self::resume_tree_history`]). An open that fails
    /// leaves the History panel as it was.
    pub(super) fn show_tree_row_history(&mut self, path: &[usize]) -> Task<Message> {
        show_tree_row_history(self, path)
    }

    /// A read of `opened` finished. A Show History waiting on it shows the
    /// panel when the panel now follows that file; a failed or overtaken read
    /// drops the request. A newer read of the same file keeps it waiting.
    pub(crate) fn resume_tree_history(&mut self, opened: &std::path::Path) -> Task<Message> {
        resume_tree_history(self, opened)
    }

    /// This file only set (not toggled) and the History panel shown.
    fn show_history_filtered(&mut self) -> Task<Message> {
        show_history_filtered(self)
    }
}

fn show_tree_row_history(app: &mut Signex, path: &[usize]) -> Task<Message> {
    use signex_widgets::tree_view::get_node;
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let Some(label) = get_node(tree, path)
        .filter(|node| tree_row_opens(node))
        .map(|node| node.label.clone())
    else {
        return Task::none();
    };
    if let Some(missing) = app.missing_child_sheet_at(path) {
        return app.offer_create_child_sheet(&missing);
    }
    // The spelling the open uses, so it compares with the tab and the read.
    let file = app
        .tree_path_to_file_path(path)
        .map(|file| app.resolve_held_spelling(file));
    let opened = app.open_tree_row(path, label);
    let Some(file) = file else {
        return opened;
    };
    if app.history_target_path().as_deref() == Some(file.as_path()) {
        app.ui_state.pending_tree_history = None;
        return Task::batch([opened, app.show_history_filtered()]);
    }
    // The latest Show History wins; one with no read to wait on drops it.
    app.ui_state.pending_tree_history = app
        .document_state
        .pending_opens
        .contains(&file)
        .then_some(file);
    opened
}

fn resume_tree_history(app: &mut Signex, opened: &std::path::Path) -> Task<Message> {
    if app.ui_state.pending_tree_history.as_deref() != Some(opened)
        || app.document_state.pending_opens.contains(opened)
    {
        return Task::none();
    }
    app.ui_state.pending_tree_history = None;
    if app.history_target_path().as_deref() != Some(opened) {
        return Task::none();
    }
    app.show_history_filtered()
}

fn show_history_filtered(app: &mut Signex) -> Task<Message> {
    use crate::panels::history::{HistoryFilterMsg, HistoryPanelMsg};
    let filtered = if app.document_view.history.ui.filter.this_file_only {
        Task::none()
    } else {
        app.handle_history_panel(HistoryPanelMsg::Filter(HistoryFilterMsg::ThisFileToggled))
    };
    let shown = app.show_panel(crate::panels::PanelKind::History);
    Task::batch([filtered, shown, app.finish_update()])
}
