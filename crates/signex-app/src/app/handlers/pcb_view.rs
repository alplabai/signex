//! The board view's layers and ratsnest (#2223). The view of each open board
//! lives in `UiState::pcb_layer_views` and is kept per board in the user's
//! preferences (#2480, `pcb_view_persist`). The one exception
//! is a layer colour: it is saved with the board (2026-11-18), so a colour
//! event is a `SetBoardOptions` undo step on the board.
//!
//! A view event acts on the board of the window it came from: the main
//! window's active board, or the board an undocked window shows.

use std::path::{Path, PathBuf};

use signex_i18n::{Localized, ids, t};
use signex_renderer::pcb::{
    BoardObject, BuiltinLayerSet, LayerSetId, PcbLayerView, PcbSnapshot, ShownLayerSet,
    board_copper_layers, board_layers, builtin_set_layers, kind_layers, listed_layers,
    signal_layers,
};
use signex_types::pcb::{LayerDef, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::theme::Color;

use crate::app::state::WindowKind;
use crate::app::{PcbViewMsg, Signex};
use crate::pcb_canvas::layer_style;

impl Signex {
    /// Apply a board-view event to the board of `window` (`None`: the main
    /// window's active board), then redraw that board.
    pub(crate) fn apply_pcb_view_event(
        &mut self,
        window: Option<iced::window::Id>,
        event: PcbViewMsg,
    ) {
        apply_pcb_view_event(self, window, event)
    }

    /// A layer colour event on the board at `path`: one `SetBoardOptions`
    /// undo step, which marks the board dirty and redraws it. Nothing when
    /// the colours already stand so.
    fn set_board_layer_colours(&mut self, path: &Path, event: PcbViewMsg) {
        set_board_layer_colours(self, path, event)
    }

    /// What the view of the board at `path` shows of its layers; the default
    /// view for a board nobody changed.
    pub(crate) fn pcb_layer_view(&self, path: &Path) -> PcbLayerView {
        pcb_layer_view(self, path)
    }

    /// The view of the board a menu opened in `window` acts on (`None`: the
    /// main window's active board); the default view without a board.
    pub(crate) fn pcb_layer_view_of_window(
        &self,
        window: Option<iced::window::Id>,
    ) -> PcbLayerView {
        pcb_layer_view_of_window(self, window)
    }

    /// The active copper layer of the board in view; the top layer without
    /// one, or while a non-copper layer is active.
    pub(crate) fn pcb_active_layer(&self) -> CopperLayer {
        pcb_active_layer(self)
    }

    /// The snapshot of `board` as the view of `path` shows it, without the
    /// ratsnest. Designators draw as the project's standard shows them
    /// (#1416). Copper off the nets in focus in the acting window
    /// (`board_focus_nets`) dims by the Preferences ▸ PCB ▸ Display amount
    /// (#2514).
    pub(crate) fn pcb_snapshot_for(&self, path: &Path, board: &PcbBoard) -> PcbSnapshot {
        pcb_snapshot_for(self, path, board)
    }

    fn pcb_unfocused_snapshot_for(&self, path: &Path, board: &PcbBoard) -> PcbSnapshot {
        pcb_unfocused_snapshot_for(self, path, board)
    }

    /// The snapshot of `board` from its document and project alone (#3513):
    /// every layer shown, no net in focus, nothing dimmed by Show only
    /// unrouted, so a render reads the same from every driver (ADR-0006).
    /// The board's own layer colours and the active variant still apply.
    pub(crate) fn pcb_document_snapshot_for(&self, path: &Path, board: &PcbBoard) -> PcbSnapshot {
        pcb_document_snapshot_for(self, path, board)
    }

    fn pcb_snapshot_in(&self, path: &Path, board: &PcbBoard, view: &PcbLayerView) -> PcbSnapshot {
        pcb_snapshot_in(self, path, board, view)
    }

    /// [`Self::pcb_snapshot_for`] for what is on the cursor: a ghost is never
    /// faded by Show only unrouted or by nets in focus, or the tool in hand
    /// could not be seen.
    pub(crate) fn pcb_ghost_snapshot_for(&self, path: &Path, board: &PcbBoard) -> PcbSnapshot {
        pcb_ghost_snapshot_for(self, path, board)
    }

    /// Show only unrouted ends with its board (#2821).
    pub(crate) fn end_only_unrouted_of(&mut self, path: &Path) {
        end_only_unrouted_of(self, path)
    }

    /// A renamed board keeps Show only unrouted, and its old path does not.
    pub(crate) fn rekey_only_unrouted(&mut self, old_path: &Path, new_path: &Path) {
        rekey_only_unrouted(self, old_path, new_path)
    }

    /// The snapshot an undocked window draws of the board at `path`: its
    /// view, with the ratsnest whenever that view draws it.
    pub(crate) fn undocked_pcb_snapshot(&self, path: &Path, board: &PcbBoard) -> PcbSnapshot {
        undocked_pcb_snapshot(self, path, board)
    }

    /// The path of the board an undocked window shows, if it shows one.
    pub(crate) fn undocked_pcb_path(&self, window: iced::window::Id) -> Option<PathBuf> {
        undocked_pcb_path(self, window)
    }

    /// The board a view event from `window` acts on: an undocked window's
    /// own board, else the main window's active one.
    pub(crate) fn pcb_view_target(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<(PathBuf, &PcbBoard)> {
        pcb_view_target(self, window)
    }

    /// The status bar pill of `window`: the active layer of the board that
    /// window shows. No pill while that layer is hidden.
    pub(crate) fn status_active_layer(
        &self,
        window: iced::window::Id,
    ) -> Option<(Localized, Localized)> {
        status_active_layer(self, window)
    }

    /// Edit the view of the board of `window` with its stackup, settle its
    /// active layer and redraw it.
    pub(crate) fn edit_pcb_view(
        &mut self,
        window: Option<iced::window::Id>,
        edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
    ) {
        edit_pcb_view(self, window, edit)
    }

    /// [`Self::edit_pcb_view`] on the open board at `path`, wherever it is
    /// shown (a command that names its document, #2394). Whether the board
    /// is open.
    pub(crate) fn edit_pcb_view_at(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
    ) -> bool {
        edit_pcb_view_at(self, path, edit)
    }

    fn edit_pcb_view_with(
        &mut self,
        path: PathBuf,
        layers: &[LayerDef],
        edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
    ) {
        edit_pcb_view_with(self, path, layers, edit)
    }

    /// Apply a board-view event to the open board at `path` (#2394).
    pub(crate) fn apply_pcb_view_event_at(&mut self, path: &Path, event: PcbViewMsg) -> bool {
        apply_pcb_view_event_at(self, path, event)
    }

    /// Redraw every canvas showing the board at `path` after its view changed.
    fn redraw_pcb_view_of(&mut self, path: &Path) {
        redraw_pcb_view_of(self, path)
    }
}

fn apply_pcb_view_event(app: &mut Signex, window: Option<iced::window::Id>, event: PcbViewMsg) {
    if is_colour_event(event) {
        if let Some(path) = app.pcb_view_target(window).map(|(path, _)| path) {
            app.set_board_layer_colours(&path, event);
        }
        return;
    }
    app.edit_pcb_view(window, |view, copper| apply_event(view, copper, event));
}

fn set_board_layer_colours(app: &mut Signex, path: &Path, event: PcbViewMsg) {
    app.edit_pcb_board_options_at(path, |options| match event {
        PcbViewMsg::LayerColourSet { layer, colour } => {
            let colour = colour.map(|[r, g, b]| Color::new(r, g, b, 0xFF));
            options.set_layer_color(layer, colour)
        }
        PcbViewMsg::LayerColoursReset => {
            let had = !options.layer_colors.is_empty();
            options.layer_colors.clear();
            had
        }
        _ => false,
    });
    app.refresh_panel_ctx();
}

fn pcb_layer_view(app: &Signex, path: &Path) -> PcbLayerView {
    app.ui_state
        .pcb_layer_views
        .get(path)
        .cloned()
        .unwrap_or_default()
}

fn pcb_layer_view_of_window(app: &Signex, window: Option<iced::window::Id>) -> PcbLayerView {
    app.pcb_view_target(window)
        .map(|(path, _)| app.pcb_layer_view(&path))
        .unwrap_or_default()
}

fn pcb_active_layer(app: &Signex) -> CopperLayer {
    app.active_tab_path()
        .and_then(|path| app.pcb_layer_view(&path).active().copper())
        .unwrap_or(CopperLayer::Top)
}

fn pcb_snapshot_for(app: &Signex, path: &Path, board: &PcbBoard) -> PcbSnapshot {
    let window = app.interaction_state.acting_window;
    let nets = app.board_focus_nets(path, window);
    app.with_focus_on(app.pcb_unfocused_snapshot_for(path, board), &nets)
}

fn pcb_unfocused_snapshot_for(app: &Signex, path: &Path, board: &PcbBoard) -> PcbSnapshot {
    app.pcb_snapshot_in(path, board, &app.pcb_layer_view(path))
}

fn pcb_document_snapshot_for(app: &Signex, path: &Path, board: &PcbBoard) -> PcbSnapshot {
    app.pcb_snapshot_in(path, board, &PcbLayerView::default())
}

fn pcb_snapshot_in(
    app: &Signex,
    path: &Path,
    board: &PcbBoard,
    view: &PcbLayerView,
) -> PcbSnapshot {
    // Footprints the active variant leaves out draw in the project's
    // not-fitted style (#3152, #3393).
    let not_fitted = app.board_not_fitted(path, board);
    let style = app.board_not_fitted_style(path);
    PcbSnapshot::from_board_fitted_in(board, view, &not_fitted, style)
        .with_designator_standard(app.document_state.designator_standard_for(path))
}

fn pcb_ghost_snapshot_for(app: &Signex, path: &Path, board: &PcbBoard) -> PcbSnapshot {
    let mut snapshot = app.pcb_unfocused_snapshot_for(path, board);
    snapshot.paint = snapshot.paint.with_board_dimmed(false);
    snapshot
}

fn end_only_unrouted_of(app: &mut Signex, path: &Path) {
    if let Some(view) = app.ui_state.pcb_layer_views.get_mut(path) {
        view.set_only_unrouted(false);
    }
}

fn rekey_only_unrouted(app: &mut Signex, old_path: &Path, new_path: &Path) {
    let views = &mut app.ui_state.pcb_layer_views;
    let Some(view) = views.get_mut(old_path).filter(|v| v.only_unrouted()) else {
        return;
    };
    view.set_only_unrouted(false);
    views
        .entry(new_path.to_path_buf())
        .or_default()
        .set_only_unrouted(true);
}

fn undocked_pcb_snapshot(app: &Signex, path: &Path, board: &PcbBoard) -> PcbSnapshot {
    let gaps = app.board_pour_edge_gaps(path, board);
    let fills = pcb_geom::zone_fills_keeping_edges(board, &gaps);
    let snapshot = app.pcb_snapshot_for(path, board).with_zone_fills(&fills);
    if !app.pcb_layer_view(path).ratsnest_drawn() {
        return snapshot;
    }
    app.interaction_state
        .pcb_ratsnest
        .apply_uncached(path, board, &fills, snapshot)
}

fn undocked_pcb_path(app: &Signex, window: iced::window::Id) -> Option<PathBuf> {
    if app.ui_state.main_window_id == Some(window) {
        return None;
    }
    let Some(WindowKind::UndockedTab { path, .. }) = app.ui_state.windows.get(&window) else {
        return None;
    };
    app.pcb_for_window(window).map(|_| path.clone())
}

fn pcb_view_target(app: &Signex, window: Option<iced::window::Id>) -> Option<(PathBuf, &PcbBoard)> {
    if let Some(path) = window.and_then(|id| app.undocked_pcb_path(id)) {
        let board = app.document_state.pcb_board(&path)?;
        return Some((path, board));
    }
    let path = app.active_tab_path()?;
    Some((path, app.active_pcb()?))
}

fn status_active_layer(app: &Signex, window: iced::window::Id) -> Option<(Localized, Localized)> {
    let shows_own_board =
        app.ui_state.main_window_id == Some(window) || app.undocked_pcb_path(window).is_some();
    if !shows_own_board {
        return None;
    }
    let (path, board) = app.pcb_view_target(Some(window))?;
    let layer = app.pcb_layer_view(&path).shown_active()?;
    let i18n = &app.ui_state.i18n;
    Some((
        t!(i18n, ids::PCB_STATUS_LAYER),
        layer_style::layer_name(i18n, &board.copper_order(), layer),
    ))
}

fn edit_pcb_view(
    app: &mut Signex,
    window: Option<iced::window::Id>,
    edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
) {
    let Some((path, board)) = app.pcb_view_target(window) else {
        return;
    };
    let layers = board.layers.clone();
    app.edit_pcb_view_with(path, &layers, edit);
}

fn edit_pcb_view_at(
    app: &mut Signex,
    path: &Path,
    edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
) -> bool {
    let Some(board) = app.document_state.pcb_board(path) else {
        return false;
    };
    let layers = board.layers.clone();
    app.edit_pcb_view_with(path.to_path_buf(), &layers, edit);
    true
}

fn edit_pcb_view_with(
    app: &mut Signex,
    path: PathBuf,
    layers: &[LayerDef],
    edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
) {
    let view = app
        .ui_state
        .pcb_layer_views
        .entry(path.clone())
        .or_default();
    edit(view, layers);
    settle(view, layers);
    app.redraw_pcb_view_of(&path);
    app.refresh_panel_ctx();
}

fn apply_pcb_view_event_at(app: &mut Signex, path: &Path, event: PcbViewMsg) -> bool {
    if is_colour_event(event) {
        if app.document_state.pcb_board(path).is_none() {
            return false;
        }
        app.set_board_layer_colours(path, event);
        return true;
    }
    app.edit_pcb_view_at(path, |view, layers| apply_event(view, layers, event))
}

fn redraw_pcb_view_of(app: &mut Signex, path: &Path) {
    if app.active_pcb().is_some() && app.active_tab_path().as_deref() == Some(path) {
        // The main canvas, its selection index and the undocked windows
        // showing the same tab.
        app.sync_pcb_canvas_from_visible_board();
    } else {
        app.repaint_undocked_boards(path);
    }
    // An undocked window's selection drops what the view now hides.
    app.refresh_undocked_pcb_highlights(path);
}

/// A hidden active layer moves on: copper to the next shown copper layer,
/// any other layer to the next shown layer of the board. While a layer set
/// is shown it moves into the set (#2394): to any shown layer of the board
/// when the set has no layer of its kind.
fn settle(view: &mut PcbLayerView, layers: &[LayerDef]) {
    let candidates = if view.active().is_copper() {
        copper_layers(layers)
    } else {
        board_layers(layers)
    };
    view.settle_active(&candidates);
    if view.layer_set().is_some() {
        view.settle_active(&board_layers(layers));
    }
}

fn copper_layers(layers: &[LayerDef]) -> Vec<PcbLayer> {
    board_copper_layers(layers)
        .into_iter()
        .map(PcbLayer::Copper)
        .collect()
}

/// Whether `event` sets layer colours, which are board data.
fn is_colour_event(event: PcbViewMsg) -> bool {
    matches!(
        event,
        PcbViewMsg::LayerColourSet { .. } | PcbViewMsg::LayerColoursReset
    )
}

/// What `event` changes in `view`; `layers` is the board's stackup.
fn apply_event(view: &mut PcbLayerView, layers: &[LayerDef], event: PcbViewMsg) {
    match event {
        PcbViewMsg::RatsnestVisibilityToggled => view.toggle_ratsnest(),
        PcbViewMsg::OriginMarkerVisibilityToggled => view.toggle_origin_marker(),
        PcbViewMsg::OrientationTileVisibilityToggled => view.toggle_orientation_tile(),
        PcbViewMsg::ActiveLayerStepped { forward } => {
            view.step_active(&board_layers(layers), forward);
        }
        PcbViewMsg::SignalLayerStepped { forward } => {
            view.step_active(&signal_layers(layers), forward);
        }
        PcbViewMsg::ActiveLayerPicked(layer) => view.set_active(layer),
        PcbViewMsg::SingleLayerModeToggled => view.toggle_single_layer(),
        PcbViewMsg::LayerVisibilityToggled(layer) => view.toggle_visibility(layer),
        PcbViewMsg::ActiveLayerVisibilityToggled => view.toggle_visibility(view.active()),
        PcbViewMsg::MultiLayerVisibilityToggled => view.toggle_multi_layer(),
        PcbViewMsg::AllLayersShown => view.show_all(),
        PcbViewMsg::LayerHidden(layer) => view.hide(layer),
        PcbViewMsg::OnlyLayerShown(layer) => view.show_only(&listed_layers(layers), layer),
        PcbViewMsg::LayerHighlightToggled(layer) => view.toggle_highlight(layer),
        PcbViewMsg::LayerKindVisibilitySet { kind, visible } => {
            view.set_layers_visible(&kind_layers(layers, kind), visible);
        }
        PcbViewMsg::BuiltinLayerSetShown(BuiltinLayerSet::All) => view.show_all(),
        PcbViewMsg::BuiltinLayerSetShown(set) => {
            let shown = ShownLayerSet {
                id: LayerSetId::Builtin(set),
                layers: builtin_set_layers(layers, set),
            };
            view.show_set(&listed_layers(layers), shown);
        }
        PcbViewMsg::BoardFlipToggled => view.toggle_flipped(),
        PcbViewMsg::LayerVisibilitySet { layer, visible } => {
            view.set_layers_visible(&[layer], visible);
        }
        // Board data: `set_board_layer_colours` runs them before a view edit.
        PcbViewMsg::LayerColourSet { .. } | PcbViewMsg::LayerColoursReset => {}
        PcbViewMsg::UsedLayersOnlySet(on) => view.set_used_only(on),
        PcbViewMsg::OnlyUnroutedToggled => view.set_only_unrouted(!view.only_unrouted()),
        PcbViewMsg::ObjectVisibilitySet { kind, visible } => {
            let kinds = match kind {
                Some(kind) => vec![kind],
                None => BoardObject::ALL
                    .into_iter()
                    .filter(|k| k.can_hide())
                    .collect(),
            };
            for kind in kinds {
                view.set_object_visible(kind, visible);
            }
        }
        PcbViewMsg::ObjectTransparencySet { kind, percent } => {
            view.set_object_transparency(kind, percent);
        }
    }
}

#[cfg(test)]
#[path = "pcb_view_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pcb_layer_tabs_tests.rs"]
mod layer_tabs_tests;

#[cfg(test)]
#[path = "pcb_layer_sets_tests.rs"]
mod layer_sets_tests;
