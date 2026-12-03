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
        let ui = &self.ui_state;
        let docs = &self.document_state;
        WorkspaceSnapshot {
            dock: settled_dock(&self.document_view.dock),
            bottom_height: ui.bottom_height,
            tiling: ui.document_tiling,
            tabs: self.open_tab_keys(),
            focused: docs.tabs.get(docs.active_tab).map(TabKey::of),
            detached: self.detached_panels(),
        }
    }

    /// The open panels in a window of their own, not in the dock. A Library
    /// alias row is the Library panel, not a window.
    fn detached_panels(&self) -> Vec<PanelKind> {
        ALL_PANELS
            .iter()
            .copied()
            .filter(|&kind| {
                kind.library_alias().is_none()
                    && self.is_panel_open(kind)
                    && self.document_view.dock.locate(kind).is_none()
            })
            .collect()
    }

    /// The open document tabs, in strip order.
    pub(crate) fn open_tab_keys(&self) -> Vec<TabKey> {
        self.document_state.tabs.iter().map(TabKey::of).collect()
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
        let before = self.canvas_bounds();
        self.restore_dock(snapshot);
        self.restore_tab_order(&snapshot.tabs);
        if let Some(focused) = &snapshot.focused {
            self.focus_tab(focused);
        }
        self.ui_state.document_tiling = snapshot.tiling;
        self.settle_document_tiling();
        self.follow_main_canvas_resize(before);
        let persist = self.persist_dock_layout_soon();
        Task::batch([persist, self.finish_update()])
    }

    fn restore_dock(&mut self, snapshot: &WorkspaceSnapshot) {
        let mut dock = settled_dock(&snapshot.dock);
        // A panel in a window of its own now stays there.
        for kind in self.detached_panels() {
            dock.close_panel(kind);
        }
        // One that was in its own window and is docked now stays docked.
        let current = &self.document_view.dock;
        for &kind in &snapshot.detached {
            match current.locate(kind) {
                Some(PanelSite::Docked(position, _)) => dock.add_panel(position, kind),
                Some(PanelSite::Floating(index)) if dock.locate(kind).is_none() => {
                    dock.floating.push(current.floating[index].clone());
                }
                Some(PanelSite::Floating(_)) | None => {}
            }
        }
        self.document_view.dock = dock;
        self.ui_state.bottom_height = snapshot.bottom_height;
        // The shown side widths follow the restored chosen widths.
        self.fit_side_docks_to_window();
    }

    /// Order the tabs as `saved` lists them; the tab in front stays in front.
    fn restore_tab_order(&mut self, saved: &[TabKey]) {
        let current = self.open_tab_keys();
        let order = restored_tab_order(&current, saved);
        if order.iter().copied().eq(0..current.len()) {
            return;
        }
        let front = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(TabKey::of);
        let mut slots: Vec<Option<crate::app::TabInfo>> =
            std::mem::take(&mut self.document_state.tabs)
                .into_iter()
                .map(Some)
                .collect();
        self.document_state.tabs = order
            .into_iter()
            .filter_map(|index| slots.get_mut(index).and_then(Option::take))
            .collect();
        let active = front
            .and_then(|key| {
                self.document_state
                    .tabs
                    .iter()
                    .position(|tab| TabKey::of(tab) == key)
            })
            .unwrap_or(0);
        // A Layer Stack tab stays after its board's, a Pin table tab after
        // its symbol's, as a tab drag keeps them.
        let active = crate::app::layer_stack_tab::keep_pages_after_boards(
            &mut self.document_state.tabs,
            active,
        );
        self.document_state.active_tab = crate::app::pin_table_tab::keep_pin_tables_after_symbols(
            &mut self.document_state.tabs,
            active,
        );
        self.ui_state.tab_dragging = None;
    }

    /// Bring the open tab `key` to the front, as a tab click does.
    fn focus_tab(&mut self, key: &TabKey) {
        let Some(index) = self
            .document_state
            .tabs
            .iter()
            .position(|tab| TabKey::of(tab) == *key)
        else {
            return;
        };
        if index == self.document_state.active_tab {
            return;
        }
        self.park_active_schematic_session();
        self.document_state.active_tab = index;
        self.sync_active_tab();
    }

    /// Save Workspace Snapshot.
    pub(crate) fn keep_workspace_snapshot(&mut self) -> Task<Message> {
        let snapshot = self.capture_workspace_snapshot();
        self.ui_state.workspace_layouts.snapshot = Some(snapshot);
        let line = t!(self.ui_state.i18n, ids::WORKSPACE_LAYOUTS_SNAPSHOT_SAVED);
        log_info(line.into_string());
        self.finish_update()
    }

    /// Restore Workspace Snapshot. The snapshot is kept, so it can be
    /// restored again.
    pub(crate) fn restore_saved_workspace_snapshot(&mut self) -> Task<Message> {
        let Some(snapshot) = self.ui_state.workspace_layouts.snapshot.clone() else {
            let line = t!(self.ui_state.i18n, ids::WORKSPACE_LAYOUTS_NO_SNAPSHOT);
            log_info(line.into_string());
            return self.finish_update();
        };
        let task = self.restore_workspace_snapshot(&snapshot);
        let line = t!(self.ui_state.i18n, ids::WORKSPACE_LAYOUTS_SNAPSHOT_RESTORED);
        log_info(line.into_string());
        task
    }
}
