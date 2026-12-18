//! Library Browser grid-interaction handlers — active-table / row
//! selection, search, sort, per-cell edit buffers, the lifecycle
//! and class filters.
//!
//! Split out of the library dispatcher (`dispatch/library`).

use super::*;

impl Signex {
    /// Active table change inside a Library Browser tab.
    pub(in crate::app::dispatch::library) fn handle_browser_select_table(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
    ) -> Task<Message> {
        handle_browser_select_table(self, library_path, table)
    }

    /// A range filter on a parameter column of a Library Browser tab. Sent
    /// per keystroke, so it skips `finish_update` and resyncs only the
    /// view caches, as the picker's filter does.
    pub(in crate::app::dispatch::library) fn handle_browser_range_filter(
        &mut self,
        library_path: std::path::PathBuf,
        msg: crate::library::messages::RangeFilterMsg,
    ) -> Task<Message> {
        handle_browser_range_filter(self, library_path, msg)
    }

    /// Search-buffer edit inside a Library Browser tab.
    pub(in crate::app::dispatch::library) fn handle_browser_search_changed(
        &mut self,
        library_path: std::path::PathBuf,
        value: String,
    ) -> Task<Message> {
        handle_browser_search_changed(self, library_path, value)
    }

    /// Column-header click — toggles sort direction on the matching key.
    pub(in crate::app::dispatch::library) fn handle_browser_sort_column(
        &mut self,
        library_path: std::path::PathBuf,
        column_key: String,
    ) -> Task<Message> {
        handle_browser_sort_column(self, library_path, column_key)
    }

    /// Row click inside the browser grid.
    pub(in crate::app::dispatch::library) fn handle_browser_select_row(
        &mut self,
        library_path: std::path::PathBuf,
        table: String,
        row_id: RowId,
    ) -> Task<Message> {
        handle_browser_select_row(self, library_path, table, row_id)
    }

    /// What the Properties sheet of the active Library Browser tab is about:
    /// `(library, table, selected row)`. `None` on any other tab.
    pub(in crate::app::dispatch::library) fn shown_browser_row(
        &self,
    ) -> Option<(std::path::PathBuf, Option<String>, Option<RowId>)> {
        shown_browser_row(self)
    }

    /// The grid's scrollable reported a new offset.
    pub(in crate::app::dispatch::library) fn handle_browser_grid_scrolled(
        &mut self,
        library_path: std::path::PathBuf,
        offset_y: f32,
    ) -> Task<Message> {
        handle_browser_grid_scrolled(self, library_path, offset_y)
    }

    /// The grid was laid out at a new height.
    pub(in crate::app::dispatch::library) fn handle_browser_grid_resized(
        &mut self,
        library_path: std::path::PathBuf,
        viewport_h: f32,
    ) -> Task<Message> {
        handle_browser_grid_resized(self, library_path, viewport_h)
    }

    /// Scroll the grid so the selected row is in view; a no-op when it
    /// already is, or is not in the filtered list. The selection can move
    /// without a click (a freshly added row), so it may be outside the
    /// window the grid builds.
    pub(in crate::app::dispatch::library) fn reveal_selected_browser_row(
        &mut self,
        library_path: &std::path::Path,
    ) -> Task<Message> {
        reveal_selected_browser_row(self, library_path)
    }

    /// User dismissed the delete confirm modal without deleting.
    pub(in crate::app::dispatch::library) fn handle_browser_delete_row_cancel(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_delete_row_cancel(self, library_path)
    }

    /// Live edit of a cell in the browser grid — updates the per-cell
    /// edit buffer.
    pub(in crate::app::dispatch::library) fn handle_browser_cell_edit(
        &mut self,
        library_path: std::path::PathBuf,
        row_id: RowId,
        column: String,
        value: String,
    ) -> Task<Message> {
        handle_browser_cell_edit(self, library_path, row_id, column, value)
    }

    /// Drop the per-cell edit buffer (Esc).
    pub(in crate::app::dispatch::library) fn handle_browser_cell_cancel(
        &mut self,
        library_path: std::path::PathBuf,
        row_id: RowId,
        column: String,
    ) -> Task<Message> {
        handle_browser_cell_cancel(self, library_path, row_id, column)
    }

    /// Pick a lifecycle filter mode for the active Library Browser tab.
    pub(in crate::app::dispatch::library) fn handle_browser_set_lifecycle_filter(
        &mut self,
        library_path: std::path::PathBuf,
        filter: crate::library::state::LifecycleFilter,
    ) -> Task<Message> {
        handle_browser_set_lifecycle_filter(self, library_path, filter)
    }

    /// Toggle the per-class filter.
    pub(in crate::app::dispatch::library) fn handle_browser_class_filter_clicked(
        &mut self,
        library_path: std::path::PathBuf,
        key: String,
    ) -> Task<Message> {
        handle_browser_class_filter_clicked(self, library_path, key)
    }
}

fn handle_browser_select_table(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
) -> Task<Message> {
    // Compare with the table on screen: before the first click
    // `active_table` is unset while the first table is shown.
    let shown = app.library.shown_browser_table(&library_path);
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        let shown = shown.or_else(|| state.active_table.clone());
        if shown.as_deref() != Some(table.as_str()) {
            // The filters name the old table's columns.
            state.range_filters = Default::default();
        }
        state.active_table = Some(table);
        state.selected_row = None;
    }
    Task::none()
}

fn handle_browser_range_filter(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    msg: crate::library::messages::RangeFilterMsg,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.range_filters.apply(msg);
        app.library.sync_view_caches_in(&app.ui_state.i18n);
    }
    Task::none()
}

fn handle_browser_search_changed(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    value: String,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.search = value.clone();
    }
    // Persisted debounced and off-thread so reopening this library
    // next session restores the same filter (#859). Per-path scoping
    // prevents two libraries from sharing the same search term.
    app.persist_library_search_soon(&library_path, &value)
}

fn handle_browser_sort_column(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    column_key: String,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.toggle_sort(column_key);
    }
    Task::none()
}

fn handle_browser_select_row(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    table: String,
    row_id: RowId,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        // Switch active table when the click lands on a row
        // in a different table — keeps the preview pane and
        // selection coherent.
        state.active_table = Some(table);
        state.selected_row = Some(row_id);
    }
    Task::none()
}

fn shown_browser_row(app: &Signex) -> Option<(std::path::PathBuf, Option<String>, Option<RowId>)> {
    let tab = app.document_state.tabs.get(app.document_state.active_tab)?;
    let crate::app::TabKind::LibraryBrowser(path) = &tab.kind else {
        return None;
    };
    let state = app.library.library_browsers.get(path)?;
    Some((path.clone(), state.active_table.clone(), state.selected_row))
}

fn handle_browser_grid_scrolled(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    offset_y: f32,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.grid_scroll.offset_y = offset_y;
    }
    Task::none()
}

fn handle_browser_grid_resized(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    viewport_h: f32,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.grid_scroll.viewport_h = viewport_h;
    }
    Task::none()
}

fn reveal_selected_browser_row(app: &mut Signex, library_path: &std::path::Path) -> Task<Message> {
    // Bring the filtered rows up to date: the row set just changed.
    app.library.sync_view_caches_in(&app.ui_state.i18n);
    let Some(index) = app.library.browser_row_position_of_selection(library_path) else {
        return Task::none();
    };
    let row_h = crate::library::browser::row_height(app.library.library_panel.row_style);
    let Some(state) = app.library.library_browsers.get_mut(library_path) else {
        return Task::none();
    };
    let Some(offset_y) =
        crate::library::browser::reveal_row_offset_at(index, state.grid_scroll, row_h)
    else {
        return Task::none();
    };
    state.grid_scroll.offset_y = offset_y;
    iced::widget::operation::scrollable::scroll_to(
        crate::library::browser::grid_scroll_id(library_path),
        iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(offset_y),
        },
        iced::widget::operation::Animation::Instant,
    )
}

fn handle_browser_delete_row_cancel(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.delete_confirm = None;
    }
    Task::none()
}

fn handle_browser_cell_edit(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    row_id: RowId,
    column: String,
    value: String,
) -> Task<Message> {
    if app.refuse_read_only_write(&library_path) {
        return Task::none();
    }
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.cell_edit.insert((row_id, column), value);
    }
    Task::none()
}

fn handle_browser_cell_cancel(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    row_id: RowId,
    column: String,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.cell_edit.remove(&(row_id, column));
    }
    Task::none()
}

fn handle_browser_set_lifecycle_filter(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    filter: crate::library::state::LifecycleFilter,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.lifecycle_filter = filter;
        // Drop the row selection so we never end up with a
        // selected row that the new filter has just hidden
        // — the side preview pane would otherwise render
        // a row the user can no longer see in the grid.
        state.selected_row = None;
    }
    Task::none()
}

fn handle_browser_class_filter_clicked(
    app: &mut Signex,
    library_path: std::path::PathBuf,
    key: String,
) -> Task<Message> {
    if let Some(state) = app.library.library_browsers.get_mut(&library_path) {
        state.class_filter = match state.class_filter.as_deref() {
            Some(current) if current == key => None,
            _ => Some(key.clone()),
        };
        // Reset selected_row in case the previously-selected row
        // is filtered out.
        state.selected_row = None;
    }
    Task::none()
}
