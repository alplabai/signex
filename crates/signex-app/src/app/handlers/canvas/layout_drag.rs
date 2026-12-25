use super::super::super::*;
use crate::app::view::canvas_region::{DockExtent, clamp_side_dock_width, fit_side_docks};
use crate::dock::{DockMessage, PanelPosition};

impl Signex {
    pub(crate) fn handle_layout_drag_started(&mut self, target: DragTarget) {
        handle_layout_drag_started(self, target)
    }

    /// The `side` dock's footprint as stored, for the width limits below.
    fn side_dock_extent(&self, side: PanelPosition) -> DockExtent {
        side_dock_extent(self, side)
    }

    /// `width` for the `side` dock, limited by the main window: the canvas
    /// keeps its minimum and the other side dock keeps its width (#2347).
    pub(crate) fn side_dock_width_in_window(&self, side: PanelPosition, width: f32) -> f32 {
        side_dock_width_in_window(self, side, width)
    }

    /// Fit the shown side-dock widths to the main window from the widths the
    /// user chose, so neither a smaller window nor the other dock opening
    /// pushes the canvas under its minimum, and a larger window grows them
    /// back (#2395). The wider dock gives way first. A minimised window
    /// reports a zero size; the shown widths are kept for the restore.
    pub(crate) fn fit_side_docks_to_window(&mut self) {
        fit_side_docks_to_window(self)
    }

    /// True while any pointer-driven drag that `handle_layout_drag_moved` or
    /// the auto-detach checks act on is in flight (panel splitter, modal,
    /// document tab, dock tab, floating panel, BOM column resize or drag, PDF
    /// pan).
    /// When false a cursor move only needs to refresh `last_mouse_pos`.
    pub fn is_layout_drag_active(&self) -> bool {
        is_layout_drag_active(self)
    }

    pub(crate) fn handle_layout_drag_moved(&mut self, x: f32, y: f32) {
        handle_layout_drag_moved(self, x, y)
    }

    /// Returns the tab index to undock when the user is dragging a
    /// document tab and the cursor crosses the main window boundary.
    pub(crate) fn check_tab_auto_detach(&self, cursor_x: f32, cursor_y: f32) -> Option<usize> {
        check_tab_auto_detach(self, cursor_x, cursor_y)
    }

    /// Scan the floating-panel list for one whose drag just crossed the
    /// main window boundary. Returns the index into `dock.floating` so
    /// the dispatcher can chain a `DetachFloatingPanel(idx)` task.
    pub(crate) fn check_floating_panel_auto_detach(
        &self,
        cursor_x: f32,
        cursor_y: f32,
    ) -> Option<usize> {
        check_floating_panel_auto_detach(self, cursor_x, cursor_y)
    }

    /// Altium-style auto-detach. While the user drags a modal's title
    /// bar, watch the cursor; if it crosses the main window boundary by
    /// more than `EDGE_THRESHOLD`, pop the modal out into its own OS
    /// window. Returns the modal that should detach, if any, so the
    /// dispatcher can chain a `DetachModal` task onto the DragMove path.
    pub(crate) fn check_modal_auto_detach(
        &self,
        cursor_x: f32,
        cursor_y: f32,
    ) -> Option<super::super::super::state::ModalId> {
        check_modal_auto_detach(self, cursor_x, cursor_y)
    }

    pub(crate) fn handle_layout_drag_finished(&mut self) {
        handle_layout_drag_finished(self)
    }
}

fn handle_layout_drag_started(app: &mut Signex, target: DragTarget) {
    crate::diagnostics::log_debug(format!("[drag] START {target:?}"));
    app.interaction_state.dragging = Some(target);
    app.interaction_state.drag_start_pos = None;
    app.interaction_state.drag_start_size = match target {
        DragTarget::LeftPanel => app.ui_state.left_width,
        DragTarget::RightPanel => app.ui_state.right_width,
        DragTarget::BottomPanel => app.ui_state.bottom_height,
        DragTarget::ComponentsSplit => app.library.components_panel.list_height,
    };
}

fn side_dock_extent(app: &Signex, side: PanelPosition) -> DockExtent {
    let dock = &app.document_view.dock;
    DockExtent {
        present: dock.has_panels(side),
        collapsed: dock.is_collapsed(side),
        size: match side {
            PanelPosition::Right => app.ui_state.right_width,
            _ => app.ui_state.left_width,
        },
    }
}

fn side_dock_width_in_window(app: &Signex, side: PanelPosition, width: f32) -> f32 {
    let other = match side {
        PanelPosition::Right => PanelPosition::Left,
        _ => PanelPosition::Right,
    };
    clamp_side_dock_width(
        width,
        app.ui_state.window_size.0,
        app.side_dock_extent(other),
    )
}

fn fit_side_docks_to_window(app: &mut Signex) {
    let (w, h) = app.ui_state.window_size;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    // A side with no width of the person's own opens at the widest width
    // its extension panels ask for (#4152).
    let asked = |kind: crate::panels::PanelKind| {
        app.extensions
            .preferred_dock_width(kind, app.ui_state.text_scale)
    };
    let preferred = |side: PanelPosition| DockExtent {
        size: app.document_view.dock.opening_width(side, asked),
        ..app.side_dock_extent(side)
    };
    let (left, right) = fit_side_docks(
        w,
        preferred(PanelPosition::Left),
        preferred(PanelPosition::Right),
    );
    app.ui_state.left_width = left;
    app.ui_state.right_width = right;
}

fn is_layout_drag_active(app: &Signex) -> bool {
    app.interaction_state.dragging.is_some()
        || app.library.components_panel.drag.is_some()
        || app.ui_state.snippets.drag.is_some()
        || app.ui_state.modal_dragging.is_some()
        || app.ui_state.tab_dragging.is_some()
        || app.document_view.dock.tab_drag.is_some()
        || app.document_view.dock.floating.iter().any(|fp| fp.dragging)
        || app
            .document_view
            .bom_preview
            .as_ref()
            .is_some_and(|p| p.column_resize.is_some() || p.column_drag.is_some())
        || app
            .document_view
            .preview
            .as_ref()
            .is_some_and(|p| p.panning.is_some())
        || app.ui_state.workspace_layouts.panes.splitter_drag.is_some()
}

fn handle_layout_drag_moved(app: &mut Signex, x: f32, y: f32) {
    app.interaction_state.last_mouse_pos = (x, y);
    // Mockup row 207: a splitter between document panes.
    app.drag_pane_splitter(x, y);
    // BOM column-resize drag: while a header's resize handle is
    // pressed, every mouse-move tick recomputes the column's
    // width as `start_width + (current_x - start_x)`. Min width
    // floors at 40 px so the column doesn't disappear.
    if let Some(preview) = app.document_view.bom_preview.as_mut()
        && let Some(resize) = preview.column_resize
    {
        let new_width = (resize.start_width + (x - resize.start_x)).max(40.0);
        preview.column_widths.insert(resize.idx, new_width);
    }
    // PDF preview pan-drag: while panning, every move tick adds
    // (cursor - press_origin) to the original pan offset so the
    // page slides under the cursor 1:1.
    if let Some(preview) = app.document_view.preview.as_mut()
        && let Some((origin, ox, oy)) = preview.panning
    {
        preview.pan = (origin.0 + (x - ox), origin.1 + (y - oy));
    }
    // Modal drag — accumulate delta into the per-modal offset so the
    // dialog slides under the cursor.
    if let Some((modal, last_x, last_y)) = app.ui_state.modal_dragging {
        let dx = x - last_x;
        let dy = y - last_y;
        let entry = app
            .ui_state
            .modal_offsets
            .entry(modal)
            .or_insert((0.0, 0.0));
        entry.0 += dx;
        entry.1 += dy;
        app.ui_state.modal_dragging = Some((modal, x, y));
    }
    if let Some(target) = app.interaction_state.dragging {
        let pos = match target {
            DragTarget::LeftPanel | DragTarget::RightPanel => x,
            DragTarget::BottomPanel | DragTarget::ComponentsSplit => y,
        };
        if app.interaction_state.drag_start_pos.is_none() {
            app.interaction_state.drag_start_pos = Some(pos);
        }
        if let Some(start) = app.interaction_state.drag_start_pos {
            let delta = pos - start;
            let (current, new_val) = match target {
                DragTarget::LeftPanel => (
                    app.ui_state.left_width,
                    app.side_dock_width_in_window(
                        PanelPosition::Left,
                        app.interaction_state.drag_start_size + delta,
                    ),
                ),
                DragTarget::RightPanel => (
                    app.ui_state.right_width,
                    app.side_dock_width_in_window(
                        PanelPosition::Right,
                        app.interaction_state.drag_start_size - delta,
                    ),
                ),
                DragTarget::BottomPanel => (
                    app.ui_state.bottom_height,
                    (app.interaction_state.drag_start_size - delta).clamp(60.0, 400.0),
                ),
                DragTarget::ComponentsSplit => (
                    app.library.components_panel.list_height,
                    crate::panels::components_panel::split::clamp_list_height(
                        app.interaction_state.drag_start_size + delta,
                    ),
                ),
            };
            // Panel sizes snap to whole px. The components split stays in exact
            // logical px: its bounds are not integral, so rounding could land
            // outside the clamp.
            let new_val = if matches!(target, DragTarget::ComponentsSplit) {
                new_val
            } else {
                new_val.round()
            };
            if (current - new_val).abs() >= 1.0 {
                let before = app.canvas_bounds();
                match target {
                    // A dock drag is what sets the preferred width.
                    DragTarget::LeftPanel => {
                        app.ui_state.left_width = new_val;
                        app.document_view
                            .dock
                            .set_dragged_width(PanelPosition::Left, new_val);
                    }
                    DragTarget::RightPanel => {
                        app.ui_state.right_width = new_val;
                        app.document_view
                            .dock
                            .set_dragged_width(PanelPosition::Right, new_val);
                    }
                    DragTarget::BottomPanel => app.ui_state.bottom_height = new_val,
                    DragTarget::ComponentsSplit => {
                        app.library.components_panel.list_height = new_val
                    }
                }
                // A dock splitter resizes the canvas like a window resize.
                app.follow_main_canvas_resize(before);
            }
        }
    }

    if let (Some((pos, idx)), Some((ox, oy))) = (
        app.document_view.dock.tab_drag,
        app.interaction_state.tab_drag_origin,
    ) {
        let dx = x - ox;
        let dy = y - oy;
        // Undock when drag clearly exits tab-strip intent.
        // Vertical exit keeps previous behavior, and a large horizontal
        // sweep also counts as exit so users can drag a right-docked tab
        // directly toward the left edge to re-dock there.
        let moved_far = (dx * dx + dy * dy).sqrt() > 60.0;
        let left_strip_vertically = dy.abs() > 28.0;
        let left_strip_horizontally = dx.abs() > 180.0;
        let left_strip = left_strip_vertically || left_strip_horizontally;
        if moved_far && left_strip {
            app.document_view
                .dock
                .update(DockMessage::UndockPanel(pos, idx));
            app.interaction_state.tab_drag_origin = None;
        }
    }

    for fp in &mut app.document_view.dock.floating {
        if fp.dragging {
            fp.x = x - fp.width / 2.0;
            fp.y = y - 15.0;
        }
    }
    app.refresh_dock_drop_preview();
    app.components_row_drag_moved(x, y);
}

fn check_tab_auto_detach(app: &Signex, cursor_x: f32, cursor_y: f32) -> Option<usize> {
    let (idx, _, _) = app.ui_state.tab_dragging?;
    // Skip if this tab is already undocked (owned by another window).
    let tab = app.document_state.tabs.get(idx)?;
    if app.ui_state.windows.values().any(
            |k| matches!(k, super::super::super::state::WindowKind::UndockedTab { path, .. } if path == &tab.path),
        ) {
            return None;
        }
    let (ww, wh) = app.ui_state.window_size;
    const EDGE_THRESHOLD: f32 = 12.0;
    let past = cursor_x < -EDGE_THRESHOLD
        || cursor_x > ww + EDGE_THRESHOLD
        || cursor_y < -EDGE_THRESHOLD
        || cursor_y > wh + EDGE_THRESHOLD;
    if past { Some(idx) } else { None }
}

fn check_floating_panel_auto_detach(app: &Signex, cursor_x: f32, cursor_y: f32) -> Option<usize> {
    let (ww, wh) = app.ui_state.window_size;
    const EDGE_THRESHOLD: f32 = 12.0;
    let past = cursor_x < -EDGE_THRESHOLD
        || cursor_x > ww + EDGE_THRESHOLD
        || cursor_y < -EDGE_THRESHOLD
        || cursor_y > wh + EDGE_THRESHOLD;
    if !past {
        return None;
    }
    app.document_view
        .dock
        .floating
        .iter()
        .position(|fp| fp.dragging)
}

fn check_modal_auto_detach(
    app: &Signex,
    cursor_x: f32,
    cursor_y: f32,
) -> Option<super::super::super::state::ModalId> {
    let (modal, _, _) = app.ui_state.modal_dragging?;
    // Skip if it's already detached — another path owns it now.
    if app.ui_state.windows.values().any(
        |k| matches!(k, super::super::super::state::WindowKind::DetachedModal(m) if *m == modal),
    ) {
        return None;
    }
    let (ww, wh) = app.ui_state.window_size;
    // Dead zone so a brief accidental graze doesn't flip the modal out.
    const EDGE_THRESHOLD: f32 = 12.0;
    let past_left = cursor_x < -EDGE_THRESHOLD;
    let past_right = cursor_x > ww + EDGE_THRESHOLD;
    let past_top = cursor_y < -EDGE_THRESHOLD;
    let past_bottom = cursor_y > wh + EDGE_THRESHOLD;
    if past_left || past_right || past_top || past_bottom {
        Some(modal)
    } else {
        None
    }
}

fn handle_layout_drag_finished(app: &mut Signex) {
    // Always release any in-flight BOM column resize on a
    // global mouse-up — the resize handle's `on_release`
    // doesn't fire reliably when the cursor leaves the handle's
    // 4 px hit zone during the drag.
    if let Some(preview) = app.document_view.bom_preview.as_mut() {
        preview.column_resize = None;
    }
    // A BOM column drag ends on any release, not only on a head (#2616).
    app.end_bom_column_drag();
    // Same belt-and-braces release for the PDF preview pan
    // drag — the on_release on the viewport mouse_area can miss
    // when the cursor leaves the modal during a fast drag.
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.panning = None;
    }
    if app.interaction_state.dragging.is_some() {
        crate::diagnostics::log_debug("[drag] END");
        app.interaction_state.dragging = None;
        app.library.components_panel.split_dragging = false;
        app.interaction_state.drag_start_pos = None;
        app.ui_state.tab_dragging = None;
        return;
    }

    app.document_view.dock.tab_drag = None;
    app.interaction_state.tab_drag_origin = None;
    app.ui_state.tab_dragging = None;
    let has_dragging = app.document_view.dock.floating.iter().any(|fp| fp.dragging);
    crate::diagnostics::log_debug(format!(
        "[dock-end] floating={} dragging={has_dragging}",
        app.document_view.dock.floating.len()
    ));
    if let Some(drag_idx) = app
        .document_view
        .dock
        .floating
        .iter()
        .position(|fp| fp.dragging)
    {
        // The same decision the preview showed.
        let target = app.dock_drop_target(drag_idx);
        crate::diagnostics::log_debug(format!("[dock-end] target={target:?}"));
        if let Some(pos) = target {
            app.document_view
                .dock
                .update(DockMessage::DockFloatingTo(drag_idx, pos));
        } else {
            app.document_view.dock.floating[drag_idx].dragging = false;
        }
    } else {
        for fp in &mut app.document_view.dock.floating {
            fp.dragging = false;
        }
    }
    app.document_view.dock.drop_preview = None;
}
