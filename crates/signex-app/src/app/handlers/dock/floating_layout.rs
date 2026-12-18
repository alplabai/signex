use crate::dock::{DockMenuRows, DockMessage, DockTabMenu, PanelPosition, drop_target};

use super::super::super::*;

impl Signex {
    /// Drop target of the floating panel at `index` for the current window
    /// and region sizes. The single decision behind the live preview and
    /// the release.
    pub(crate) fn dock_drop_target(&self, index: usize) -> Option<PanelPosition> {
        dock_drop_target(self, index)
    }

    /// Store the region the dragged floating panel would dock into, for the
    /// view to draw. Call after every move of a dragged panel.
    pub(crate) fn refresh_dock_drop_preview(&mut self) {
        refresh_dock_drop_preview(self)
    }

    pub(super) fn handle_dock_floating_layout_message(
        &mut self,
        dock_message: &DockMessage,
    ) -> bool {
        handle_dock_floating_layout_message(self, dock_message)
    }
}

fn dock_drop_target(app: &Signex, index: usize) -> Option<PanelPosition> {
    let panel = app.document_view.dock.floating.get(index)?;
    let ui = &app.ui_state;
    let geometry = app.document_view.dock.drop_geometry(
        ui.window_size,
        (ui.left_width, ui.right_width, ui.bottom_height),
    );
    drop_target(panel, &geometry)
}

fn refresh_dock_drop_preview(app: &mut Signex) {
    let target = app
        .document_view
        .dock
        .floating
        .iter()
        .position(|fp| fp.dragging)
        .and_then(|index| app.dock_drop_target(index));
    app.document_view.dock.drop_preview = target;
}

fn handle_dock_floating_layout_message(app: &mut Signex, dock_message: &DockMessage) -> bool {
    match dock_message {
        DockMessage::TabDragStart(..) => {
            app.interaction_state.tab_drag_origin = Some(app.interaction_state.last_mouse_pos);
            false
        }
        DockMessage::TabContextMenuRequested(position, index) => {
            app.close_all_context_menus();
            let (x, y) = app.interaction_state.last_mouse_pos;
            let kind = app
                .document_view
                .dock
                .panel_kinds(*position)
                .get(*index)
                .copied();
            app.document_view.dock.tab_menu = kind.map(|kind| DockTabMenu {
                kind,
                x,
                y,
                rows: DockMenuRows::Tab(*position),
                window: None,
            });
            true
        }
        DockMessage::FloatingDragEnd(index) => {
            let index = *index;
            let target = app.dock_drop_target(index);
            crate::diagnostics::log_debug(format!("[dock-back] fp={index} target={target:?}"));
            if let Some(position) = target {
                app.document_view
                    .dock
                    .update(DockMessage::DockFloatingTo(index, position));
            }
            app.document_view.dock.drop_preview = None;
            true
        }
        _ => false,
    }
}
