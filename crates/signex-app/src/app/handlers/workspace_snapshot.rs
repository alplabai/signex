//! The workspace snapshot (#3069): Save Workspace Snapshot keeps the whole
//! workspace, Restore Workspace Snapshot puts it back exactly. The full-window
//! extension surface (#3070) restores through the same function when it is
//! left. The data and its rules are `crate::workspace_layouts::snapshot`.
//! Design: docs/WORKSPACE_LAYOUTS.md, "Workspace snapshot".

use iced::Task;
use signex_i18n::{ids, t};

use crate::app::{Message, Signex};
use crate::diagnostics::log_info;
use crate::dock::PanelSite;
use crate::panels::{ALL_PANELS, PanelKind};
use crate::workspace_layouts::snapshot::{restored_tab_order, settled_dock};
use crate::workspace_layouts::{TabKey, WorkspaceSnapshot};

impl Signex {
    /// The whole workspace as it is now.
    pub(crate) fn capture_workspace_snapshot(&self) -> WorkspaceSnapshot {
        capture_workspace_snapshot(self)
    }

    /// The open panels in a window of their own, not in the dock. A Library
    /// alias row is the Library panel, not a window.
    fn detached_panels(&self) -> Vec<PanelKind> {
        detached_panels(self)
    }

    /// The open document tabs, in strip order.
    pub(crate) fn open_tab_keys(&self) -> Vec<TabKey> {
        open_tab_keys(self)
    }

    /// Put `snapshot`'s workspace back: the dock as it was, the dock sizes,
    /// the split, the tab order and the focused document. Documents are
    /// never opened or closed: a tab that closed since is skipped, one opened
    /// since goes after the saved ones, and a focused tab that closed leaves
    /// the focus where it is. A panel now in a window of its own stays there,
    /// and one docked since it was in its own window stays docked.
    pub(crate) fn restore_workspace_snapshot(
        &mut self,
        snapshot: &WorkspaceSnapshot,
    ) -> Task<Message> {
        restore_workspace_snapshot(self, snapshot)
    }

    fn restore_dock(&mut self, snapshot: &WorkspaceSnapshot) {
        restore_dock(self, snapshot)
    }

    /// Order the tabs as `saved` lists them; the tab in front stays in front.
    fn restore_tab_order(&mut self, saved: &[TabKey]) {
        restore_tab_order(self, saved)
    }

    /// Bring the open tab `key` to the front, as a tab click does.
    fn focus_tab(&mut self, key: &TabKey) {
        focus_tab(self, key)
    }

    /// Save Workspace Snapshot.
    pub(crate) fn keep_workspace_snapshot(&mut self) -> Task<Message> {
        keep_workspace_snapshot(self)
    }

    /// Restore Workspace Snapshot. The snapshot is kept, so it can be
    /// restored again.
    pub(crate) fn restore_saved_workspace_snapshot(&mut self) -> Task<Message> {
        restore_saved_workspace_snapshot(self)
    }
}

fn capture_workspace_snapshot(app: &Signex) -> WorkspaceSnapshot {
    let ui = &app.ui_state;
    let docs = &app.document_state;
    WorkspaceSnapshot {
        dock: settled_dock(&app.document_view.dock),
        bottom_height: ui.bottom_height,
        tiling: ui.document_tiling,
        tabs: app.open_tab_keys(),
        focused: docs.tabs.get(docs.active_tab).map(TabKey::of),
        detached: app.detached_panels(),
    }
}

fn detached_panels(app: &Signex) -> Vec<PanelKind> {
    ALL_PANELS
        .iter()
        .copied()
        .filter(|&kind| {
            kind.library_alias().is_none()
                && app.is_panel_open(kind)
                && app.document_view.dock.locate(kind).is_none()
        })
        .collect()
}

fn open_tab_keys(app: &Signex) -> Vec<TabKey> {
    app.document_state.tabs.iter().map(TabKey::of).collect()
}

fn restore_workspace_snapshot(app: &mut Signex, snapshot: &WorkspaceSnapshot) -> Task<Message> {
    let before = app.canvas_bounds();
    app.restore_dock(snapshot);
    app.restore_tab_order(&snapshot.tabs);
    if let Some(focused) = &snapshot.focused {
        app.focus_tab(focused);
    }
    app.ui_state.document_tiling = snapshot.tiling;
    app.settle_document_tiling();
    app.follow_main_canvas_resize(before);
    let persist = app.persist_dock_layout_soon();
    Task::batch([persist, app.finish_update()])
}

fn restore_dock(app: &mut Signex, snapshot: &WorkspaceSnapshot) {
    let mut dock = settled_dock(&snapshot.dock);
    // A panel in a window of its own now stays there.
    for kind in app.detached_panels() {
        dock.close_panel(kind);
    }
    // One that was in its own window and is docked now stays docked.
    let current = &app.document_view.dock;
    for &kind in &snapshot.detached {
        match current.locate(kind) {
            Some(PanelSite::Docked(position, _)) => dock.add_panel(position, kind),
            Some(PanelSite::Floating(index)) if dock.locate(kind).is_none() => {
                dock.floating.push(current.floating[index].clone());
            }
            Some(PanelSite::Floating(_)) | None => {}
        }
    }
    app.document_view.dock = dock;
    app.ui_state.bottom_height = snapshot.bottom_height;
    // The shown side widths follow the restored chosen widths.
    app.fit_side_docks_to_window();
}

fn restore_tab_order(app: &mut Signex, saved: &[TabKey]) {
    let current = app.open_tab_keys();
    let order = restored_tab_order(&current, saved);
    if order.iter().copied().eq(0..current.len()) {
        return;
    }
    let front = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .map(TabKey::of);
    let mut slots: Vec<Option<crate::app::TabInfo>> = std::mem::take(&mut app.document_state.tabs)
        .into_iter()
        .map(Some)
        .collect();
    app.document_state.tabs = order
        .into_iter()
        .filter_map(|index| slots.get_mut(index).and_then(Option::take))
        .collect();
    let active = front
        .and_then(|key| {
            app.document_state
                .tabs
                .iter()
                .position(|tab| TabKey::of(tab) == key)
        })
        .unwrap_or(0);
    // A Layer Stack tab stays after its board's, a Pin table tab after
    // its symbol's, as a tab drag keeps them.
    let active =
        crate::app::layer_stack_tab::keep_pages_after_boards(&mut app.document_state.tabs, active);
    app.document_state.active_tab = crate::app::pin_table_tab::keep_pin_tables_after_symbols(
        &mut app.document_state.tabs,
        active,
    );
    app.ui_state.tab_dragging = None;
}

fn focus_tab(app: &mut Signex, key: &TabKey) {
    let Some(index) = app
        .document_state
        .tabs
        .iter()
        .position(|tab| TabKey::of(tab) == *key)
    else {
        return;
    };
    if index == app.document_state.active_tab {
        return;
    }
    app.park_active_schematic_session();
    app.document_state.active_tab = index;
    app.sync_active_tab();
}

fn keep_workspace_snapshot(app: &mut Signex) -> Task<Message> {
    let snapshot = app.capture_workspace_snapshot();
    app.ui_state.workspace_layouts.snapshot = Some(snapshot);
    let line = t!(app.ui_state.i18n, ids::WORKSPACE_LAYOUTS_SNAPSHOT_SAVED);
    log_info(line.into_string());
    app.finish_update()
}

fn restore_saved_workspace_snapshot(app: &mut Signex) -> Task<Message> {
    let Some(snapshot) = app.ui_state.workspace_layouts.snapshot.clone() else {
        let line = t!(app.ui_state.i18n, ids::WORKSPACE_LAYOUTS_NO_SNAPSHOT);
        log_info(line.into_string());
        return app.finish_update();
    };
    let task = app.restore_workspace_snapshot(&snapshot);
    let line = t!(app.ui_state.i18n, ids::WORKSPACE_LAYOUTS_SNAPSHOT_RESTORED);
    log_info(line.into_string());
    task
}
