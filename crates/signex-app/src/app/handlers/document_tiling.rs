//! View ▸ Window ▸ Tile in the main window (#2249): the docked documents in panes,
//! side by side (Tile Vertically) or stacked (Tile Horizontally), the
//! direction the undocked windows are arranged in (#2247). The focused pane
//! is the active tab and draws on the main canvases; every other pane draws
//! its document on a canvas of its own and makes it active on a press.
//! Untile, or closing down to one document, goes back to one pane. See
//! docs/MENU_BAR.md#window-tile.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::{Message, Signex, TileLayout};
use crate::document_panes::PaneId;

impl Signex {
    /// The tabs the main window shows, by index in tab-strip order: every tab
    /// that is not in a window of its own.
    #[must_use]
    pub fn docked_tab_indices(&self) -> Vec<usize> {
        docked_tab_indices(self)
    }

    /// `path` moved to a window of its own: if it was main's active tab,
    /// main shows the nearest docked tab instead. With none left it stays.
    pub(crate) fn leave_undocked_active_tab(&mut self, path: &std::path::Path) {
        leave_undocked_active_tab(self, path)
    }

    /// What the main window had under way on `path`, which it no longer
    /// shows, ends: a route lands, a carry drops, a wire main is drawing is
    /// discarded (one drawn in another window stays). Called while `path`
    /// is still the active tab.
    fn end_main_work_on(&mut self, path: &std::path::Path) {
        end_main_work_on(self, path)
    }

    /// A wire being drawn in `window`, which is closing, ends with it: it
    /// must not continue on the sheet main shows.
    pub(crate) fn end_wire_of_window(&mut self, window: iced::window::Id) {
        end_wire_of_window(self, window)
    }

    /// A tool paused in `window`, or a dimension, Bezier or curve begun
    /// there, ends with the closing window: those points must not go on to
    /// the sheet main shows.
    pub(crate) fn end_pause_of_window(&mut self, window: iced::window::Id) {
        end_pause_of_window(self, window)
    }

    /// `path` came back from its own window: main shows it, as it did
    /// before the window took it, and ends what it had under way on the tab
    /// it leaves. A closed document has no tab to show.
    pub(crate) fn show_redocked_tab(&mut self, path: &std::path::Path) {
        show_redocked_tab(self, path)
    }

    /// Two documents or more can share the main window in panes.
    pub(crate) fn can_tile_documents(&self) -> bool {
        can_tile_documents(self)
    }

    /// The layout and the tab of each pane when the main window is tiled:
    /// two panes or more, the active tab among them. A second view repeats
    /// its tab (`tiled_pane_view` says which pane has the focus).
    #[must_use]
    pub fn tiled_panes(&self) -> Option<(TileLayout, Vec<usize>)> {
        tiled_panes(self)
    }

    /// View ▸ Window ▸ Tile: the docked documents into panes, and the main window
    /// with the undocked document windows over its screen. Either alone is
    /// done when the other has nothing to arrange. A split made by a drop
    /// (mockup row 207) gives way to one pane per document; Tile Grid makes
    /// a split of its own, kept for the project.
    pub(crate) fn tile(&mut self, layout: TileLayout) -> Task<Message> {
        tile(self, layout)
    }

    /// Show the docked documents in `layout` panes; `false` with fewer than
    /// two.
    fn tile_documents(&mut self, layout: TileLayout) -> bool {
        tile_documents(self, layout)
    }

    /// View ▸ Window ▸ Untile: the active document fills the main window
    /// again. A split made by a drop is merged and forgotten for its project.
    pub(crate) fn untile_documents(&mut self) -> Task<Message> {
        untile_documents(self)
    }

    /// A press on pane `pane` (its place among the panes): it takes the
    /// focus and the document it draws becomes the active one, as a tab
    /// click would make it. A second view of the active document only
    /// takes the focus.
    pub(crate) fn focus_tile_pane(&mut self, pane: usize) -> Task<Message> {
        focus_tile_pane(self, pane)
    }

    /// After a tab closed, undocked or came back: fewer than two docked
    /// documents end the tiling (a split ends under two panes), and every
    /// unfocused pane gets its canvas. When the focus moved to another pane,
    /// each pane keeps its own view (`pane_views`).
    pub(crate) fn settle_document_tiling(&mut self) {
        settle_document_tiling(self)
    }

    /// A canvas for each unfocused schematic or board pane, kept while the
    /// pane stays unfocused; the focused pane's and the gone panes' dropped.
    /// A pane that was focused gets a fresh one from its document as it is
    /// now. Each pane has its own, so two views of one document that are
    /// both unfocused keep their own pan and zoom (#3251).
    pub(crate) fn refresh_tile_pane_canvases(&mut self) {
        refresh_tile_pane_canvases(self)
    }

    /// A schematic canvas of its own for the sheet at `path` on a `paper`
    /// (width, height) mm sheet: its document drawn from the first frame,
    /// fitted to the sheet, with fresh pan, zoom and selection. An undocked
    /// window and an unfocused tile pane each draw on one.
    pub(crate) fn seeded_canvas_slot(
        &self,
        path: &Path,
        paper: (f32, f32),
    ) -> crate::canvas::CanvasSlot {
        seeded_canvas_slot(self, path, paper)
    }
}

fn docked_tab_indices(app: &Signex) -> Vec<usize> {
    let elsewhere: HashSet<usize> = app
        .ui_state
        .windows
        .values()
        .filter_map(|kind| app.document_state.tab_index_of_window_kind(kind).flatten())
        .collect();
    (0..app.document_state.tabs.len())
        .filter(|index| !elsewhere.contains(index))
        .collect()
}

fn leave_undocked_active_tab(app: &mut Signex, path: &std::path::Path) {
    let active = app.document_state.active_tab;
    let shown = app.document_state.tabs.get(active);
    // A document page tab stays in main when its owner leaves.
    if shown.is_none_or(|tab| tab.path != path || tab.kind.is_document_page()) {
        return;
    }
    let nearest = app
        .docked_tab_indices()
        .into_iter()
        .min_by_key(|index| index.abs_diff(active));
    if let Some(next) = nearest {
        app.end_main_work_on(path);
        app.park_active_schematic_session();
        app.document_state.active_tab = next;
        app.sync_active_tab();
    }
}

fn end_main_work_on(app: &mut Signex, path: &std::path::Path) {
    if app.own_board_tool().is_some() {
        app.release_board_tool();
    }
    if app.has_own_pcb_carry() {
        app.end_pcb_carry();
    }
    let state = &mut app.interaction_state;
    if state
        .pcb_query
        .measure
        .as_ref()
        .is_some_and(|measure| measure.is_for(Some(path), None))
    {
        state.pcb_query.measure = None;
    }
    if state
        .pcb_guide_place
        .as_ref()
        .is_some_and(|(armed, _)| armed == path)
    {
        state.pcb_guide_place = None;
    }
    if state.pcb_origin_place.as_deref() == Some(path) {
        state.pcb_origin_place = None;
    }
    if state
        .pcb_arrange_box
        .as_ref()
        .is_some_and(|armed| armed.path == path)
    {
        state.pcb_arrange_box = None;
    }
    if state.wire_drawing && state.wire_window.is_none() {
        state.wire_drawing = false;
        state.wire_points.clear();
        let canvas = state.active_canvas_mut();
        canvas.wire_preview.clear();
        canvas.drawing_mode = false;
        canvas.tool_preview = None;
        state.current_tool = crate::app::Tool::Select;
    }
}

fn end_wire_of_window(app: &mut Signex, window: iced::window::Id) {
    let state = &mut app.interaction_state;
    if state.wire_drawing && state.wire_window == Some(window) {
        state.wire_drawing = false;
        state.wire_points.clear();
        state.current_tool = crate::app::Tool::Select;
    }
}

fn end_pause_of_window(app: &mut Signex, window: iced::window::Id) {
    let state = &mut app.interaction_state;
    let is_paused_here = matches!(
        state.placement_pause,
        Some(crate::app::state::SheetPlacementPause::Sheet { window: Some(w), .. })
            if w == window
    );
    if !is_paused_here && state.held_points_window() != Some(Some(window)) {
        return;
    }
    if is_paused_here {
        state.placement_pause = None;
        if let Some(canvas) = state.canvases.get_mut(&window) {
            canvas.placement_paused = false;
        }
    }
    let tool = &mut state.annotation_tool;
    tool.points.clear();
    tool.paused_with = None;
    tool.dimension.end_dimension();
    app.drop_dimension_form_draft();
    app.sync_annotation_draft();
}

fn show_redocked_tab(app: &mut Signex, path: &std::path::Path) {
    let index = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == path);
    if let Some(index) = index.filter(|index| *index != app.document_state.active_tab) {
        if let Some(leaving) = app.active_tab_path() {
            app.end_main_work_on(&leaving);
        }
        app.park_active_schematic_session();
        app.document_state.active_tab = index;
        app.sync_active_tab();
    }
}

fn can_tile_documents(app: &Signex) -> bool {
    app.docked_tab_indices().len() >= 2
}

fn tiled_panes(app: &Signex) -> Option<(TileLayout, Vec<usize>)> {
    app.tiled_pane_view().map(|view| (view.layout, view.tabs))
}

fn tile(app: &mut Signex, layout: TileLayout) -> Task<Message> {
    let (panes, forgotten) = if layout == TileLayout::Grid {
        app.tile_documents_grid()
    } else {
        let forgotten = app.forget_document_split();
        (app.tile_documents(layout), forgotten)
    };
    if app.tile_plan(layout).is_some() {
        return Task::batch([forgotten, app.tile_windows(layout)]);
    }
    if !panes {
        crate::diagnostics::log_warning(
            "Tile: needs two documents in the main window, or an undocked document window \
                 and a main window whose screen is known; nothing was arranged.",
        );
    }
    forgotten
}

fn tile_documents(app: &mut Signex, layout: TileLayout) -> bool {
    let count = app.docked_tab_indices().len();
    if count < 2 {
        return false;
    }
    let before = app.canvas_bounds();
    app.ui_state.document_tiling = Some(layout);
    app.refresh_tile_pane_canvases();
    app.finish_pane_handover(None);
    app.follow_main_canvas_resize(before);
    crate::diagnostics::log_info(format!(
        "Tile: {count} documents {} in the main window",
        match layout {
            TileLayout::SideBySide => "side by side",
            TileLayout::Stacked => "one above the other",
            TileLayout::Grid => "in a grid",
        }
    ));
    true
}

fn untile_documents(app: &mut Signex) -> Task<Message> {
    if app.ui_state.document_tiling.is_none() {
        return Task::none();
    }
    let before = app.canvas_bounds();
    let forgotten = app.forget_document_split();
    app.ui_state.document_tiling = None;
    app.interaction_state.tile_panes = Default::default();
    app.finish_pane_handover(None);
    app.follow_main_canvas_resize(before);
    forgotten
}

fn focus_tile_pane(app: &mut Signex, pane: usize) -> Task<Message> {
    let Some(view) = app.tiled_pane_view() else {
        return Task::none();
    };
    let Some(&drawn) = view.tabs.get(pane).filter(|_| pane != view.focused) else {
        return Task::none();
    };
    let before = app.canvas_bounds();
    let tab = app.focus_split_pane(pane).unwrap_or(drawn);
    if tab == app.document_state.active_tab {
        // A second view: the views of the two panes change places.
        app.settle_document_tiling();
    } else {
        app.park_active_schematic_session();
        app.document_state.active_tab = tab;
        app.sync_active_tab();
    }
    app.follow_main_canvas_resize(before);
    Task::none()
}

fn settle_document_tiling(app: &mut Signex) {
    let is_split = app.settle_document_panes();
    if !is_split && app.ui_state.document_tiling.is_some() && !app.can_tile_documents() {
        app.ui_state.document_tiling = None;
    }
    let handover = app.pane_handover();
    app.refresh_tile_pane_canvases();
    app.finish_pane_handover(handover);
}

fn refresh_tile_pane_canvases(app: &mut Signex) {
    let Some(view) = app.tiled_pane_view() else {
        app.interaction_state.tile_panes = Default::default();
        return;
    };
    // A second view of the active document is an unfocused pane too.
    let shown: Vec<(PathBuf, Option<PaneId>)> = view
        .tabs
        .iter()
        .zip(&view.ids)
        .enumerate()
        .filter(|(n, _)| *n != view.focused)
        .filter_map(|(_, (&index, &id))| Some((app.document_state.tabs.get(index)?, id)))
        .map(|(tab, id)| (tab.path.clone(), id))
        .collect();
    let is_shown =
        |path: &Path, id: Option<PaneId>| shown.iter().any(|(p, i)| p == path && *i == id);
    let tile_panes = &mut app.interaction_state.tile_panes;
    tile_panes.schematic.follow_tiling_change(&shown);
    tile_panes.board.follow_tiling_change(&shown);
    tile_panes.schematic.retain(is_shown);
    tile_panes.board.retain(is_shown);
    for (path, id) in shown.clone() {
        let missing_sheet = !app
            .interaction_state
            .tile_panes
            .schematic
            .contains(&path, id);
        if missing_sheet && let Some(engine) = app.document_state.engines.get(&path) {
            let size = crate::app::projector::effective_paper_size(&engine.document().paper_size);
            let paper = crate::panels::paper_dimensions(&size);
            let slot = app.seeded_canvas_slot(&path, paper);
            app.interaction_state
                .tile_panes
                .schematic
                .insert_for(path.clone(), id, slot);
        }
        if !app.interaction_state.tile_panes.board.contains(&path, id)
            && let Some(board) = app.new_pcb_canvas_for(&path)
        {
            let boards = &mut app.interaction_state.tile_panes.board;
            boards.insert_for(path, id, board);
        }
    }
}

fn seeded_canvas_slot(app: &Signex, path: &Path, paper: (f32, f32)) -> crate::canvas::CanvasSlot {
    let mut slot = crate::canvas::CanvasSlot::new();
    if let Some(engine) = app.document_state.engines.get(path) {
        slot.set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet_at(
                engine.document(),
                engine.revision(),
            ),
        ));
    }
    // Theme, snap and grid are read from `UiState` in `view` (#631); the
    // paper, frame, special strings and designators are the document's.
    slot.paper_width_mm = paper.0;
    slot.paper_height_mm = paper.1;
    slot.sheet_frame = app.sheet_frame_for_path(path, paper.0, paper.1);
    slot.special_strings = app.special_strings_for_path(path);
    slot.designators = app.designators_for_path(path);
    slot.fit_to_sheet();
    slot
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::handlers::menu::export::tests as fx;
    use crate::app::{TabInfo, TabKind, TileLayout};
    use signex_engine::DocumentPatch;

    /// A change to the sheet of an unfocused pane redraws that pane, as it
    /// redraws an undocked window on the sheet.
    #[test]
    fn a_change_to_an_unfocused_sheet_redraws_its_pane() {
        let dir = "/w/tile-panes";
        let mut app = fx::app_workspace(dir, &["left.snxsch", "right.snxsch"]);
        let paths = ["left.snxsch", "right.snxsch"].map(|name| PathBuf::from(dir).join(name));
        for path in &paths {
            fx::open_with(
                &mut app.document_state,
                path,
                fx::sheet_with_net("R1", "N1", &[]),
            );
            app.document_state.tabs.push(TabInfo {
                title: path.display().to_string(),
                path: path.clone(),
                project_id: None,
                kind: TabKind::Schematic,
            });
        }
        app.document_state.active_tab = 1;
        app.document_state.active_path = Some(paths[1].clone());
        let _task = app.tile(TileLayout::SideBySide);
        let clears = app
            .interaction_state
            .tile_panes
            .schematic
            .only(&paths[0])
            .content_cache_clears;

        app.after_sheet_change(&paths[0], DocumentPatch::NET_COLORS);

        let pane = app.interaction_state.tile_panes.schematic.only(&paths[0]);
        assert!(pane.content_cache_clears > clears, "the pane redraws");
    }
}
