//! Each pane keeps its own view (mockup row 207, #1307). The focused pane
//! draws on the main canvases and every other pane on a canvas of its own
//! (`InteractionState::tile_panes`). When the focus moves to another pane,
//! the main canvases take that pane's pan and zoom, and the pane left
//! behind keeps the view the main canvases had; two views of one sheet swap
//! their selections too, so the Properties panel follows the focused pane.
//! Sync Zoom with Other Pane gives the other panes the focused pane's zoom.
//! Design: docs/MENU_BAR.md, "Panes".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::schematic::SelectedItem;

use super::document_pane_actions::PaneOutcome;
use super::document_panes::TiledPanes;
use crate::app::Signex;
use crate::document_panes::{PaneCamera, PaneId, SplitRefusal, zoom_kept_centre};

/// An unfocused pane's canvas key: its document and the split's id of the
/// pane (`None` under plain tiling).
type PaneKey = (PathBuf, Option<PaneId>);

/// What moves between the main canvases and a pane canvas when the focus
/// moves to another pane.
pub(crate) struct PaneHandover {
    /// The document and pane the main canvases drew, their view and, for a
    /// second view of the same sheet, their selection.
    leaving: Option<(PaneKey, PaneCamera, Option<Vec<SelectedItem>>)>,
    /// The view of the pane now focused, read from its own canvas, and its
    /// selection for a second view of the same sheet.
    arriving: Option<(PaneCamera, Option<Vec<SelectedItem>>)>,
    /// The document of the pane now focused.
    focused: PathBuf,
}

impl Signex {
    /// The view of `path` on the main canvases: the sheet canvas for a
    /// sheet, the board canvas for a board, none for anything else.
    fn main_camera_of(&self, path: &Path) -> Option<PaneCamera> {
        main_camera_of(self, path)
    }

    /// The view of the unfocused canvas of pane `pane` drawing `path`, and
    /// its selection when it is a sheet.
    fn pane_camera_of(
        &self,
        path: &Path,
        pane: Option<PaneId>,
    ) -> Option<(PaneCamera, Option<Vec<SelectedItem>>)> {
        pane_camera_of(self, path, pane)
    }

    /// The document pane `n` of `view` draws.
    fn pane_document(&self, view: &TiledPanes, n: usize) -> Option<PathBuf> {
        pane_document(self, view, n)
    }

    /// The document pane `n` of `view` draws, and the pane's id: the key of
    /// its own canvas while it is unfocused.
    fn pane_key(&self, view: &TiledPanes, n: usize) -> Option<PaneKey> {
        pane_key(self, view, n)
    }

    /// Read after the panes settled and before their canvases are
    /// refreshed: when the focus moved to another pane since the last
    /// settle, what the hand-over takes. Never inside a window's event,
    /// whose canvases are swapped into the main slots.
    pub(crate) fn pane_handover(&self) -> Option<PaneHandover> {
        pane_handover(self)
    }

    /// After the pane canvases were refreshed: `handover` is made, and the
    /// focused pane is noted for the next settle.
    pub(crate) fn finish_pane_handover(&mut self, handover: Option<PaneHandover>) {
        finish_pane_handover(self, handover)
    }

    /// The focused pane's document takes the view its pane had; the pane
    /// left behind keeps the view the main canvases had.
    fn hand_over_pane_views(&mut self, handover: PaneHandover) {
        hand_over_pane_views(self, handover)
    }

    /// The zoom of pane `n` of `view` in percent; `None` for a pane that
    /// shows no sheet or board.
    pub(crate) fn pane_zoom_percent(&self, view: &TiledPanes, n: usize) -> Option<f64> {
        pane_zoom_percent(self, view, n)
    }

    /// Sync Zoom with Other Pane: every other pane that shows a sheet or a
    /// board takes the focused pane's zoom about its own centre.
    pub(crate) fn sync_pane_zoom(&mut self) -> PaneOutcome {
        sync_pane_zoom(self)
    }
}

fn main_camera_of(app: &Signex, path: &Path) -> Option<PaneCamera> {
    if app.document_state.engines.contains_key(path) {
        return Some(app.interaction_state.canvas.live_camera());
    }
    app.document_state
        .pcb_board(path)
        .map(|_| app.interaction_state.pcb_canvas.live_camera())
}

fn pane_camera_of(
    app: &Signex,
    path: &Path,
    pane: Option<PaneId>,
) -> Option<(PaneCamera, Option<Vec<SelectedItem>>)> {
    let panes = &app.interaction_state.tile_panes;
    if let Some(slot) = panes.schematic.of(path, pane) {
        return Some((slot.live_camera(), Some(slot.selected.clone())));
    }
    panes
        .board
        .of(path, pane)
        .map(|board| (board.live_camera(), None))
}

fn pane_document(app: &Signex, view: &TiledPanes, n: usize) -> Option<PathBuf> {
    let tab = app.document_state.tabs.get(*view.tabs.get(n)?)?;
    Some(tab.path.clone())
}

fn pane_key(app: &Signex, view: &TiledPanes, n: usize) -> Option<PaneKey> {
    let path = app.pane_document(view, n)?;
    Some((path, view.ids.get(n).copied().flatten()))
}

fn pane_handover(app: &Signex) -> Option<PaneHandover> {
    if app.interaction_state.acting_window.is_some() {
        return None;
    }
    let view = app.tiled_pane_view()?;
    let focused = app.pane_document(&view, view.focused)?;
    let (was_pane, was_path) = app.ui_state.workspace_layouts.panes.focus.clone()?;
    // By id: an earlier pane that closed moved this one's place, not
    // the focus.
    if was_pane == view.focused_id && was_path == focused {
        return None;
    }
    let same = was_path == focused;
    let is_sheet = app.document_state.engines.contains_key(&was_path);
    let leaving = app.main_camera_of(&was_path).map(|camera| {
        let selected = (same && is_sheet).then(|| app.interaction_state.canvas.selected.clone());
        ((was_path.clone(), was_pane), camera, selected)
    });
    let arriving = app
        .pane_camera_of(&focused, view.focused_id)
        .map(|(camera, selected)| (camera, selected.filter(|_| same)));
    Some(PaneHandover {
        leaving,
        arriving,
        focused,
    })
}

fn finish_pane_handover(app: &mut Signex, handover: Option<PaneHandover>) {
    if let Some(handover) = handover {
        app.hand_over_pane_views(handover);
    }
    if app.interaction_state.acting_window.is_some() {
        return;
    }
    let focus = app.tiled_pane_view().and_then(|view| {
        let path = app.pane_document(&view, view.focused)?;
        Some((view.focused_id, path))
    });
    app.ui_state.workspace_layouts.panes.focus = focus;
}

fn hand_over_pane_views(app: &mut Signex, handover: PaneHandover) {
    let PaneHandover {
        leaving,
        arriving,
        focused,
    } = handover;
    let is_sheet = app.document_state.engines.contains_key(&focused);
    if let Some((camera, selected)) = arriving {
        if is_sheet {
            let canvas = &mut app.interaction_state.canvas;
            canvas.set_pane_camera(camera);
            if let Some(selected) = selected {
                canvas.selected = selected;
            }
        } else if app.document_state.pcb_board(&focused).is_some() {
            app.interaction_state.pcb_canvas.set_pane_camera(camera);
        }
    }
    if let Some(((path, pane), camera, selected)) = leaving {
        let panes = &mut app.interaction_state.tile_panes;
        if let Some(slot) = panes.schematic.of_mut(&path, pane) {
            slot.set_pane_camera(camera);
            if let Some(selected) = selected {
                slot.selected = selected;
                slot.clear_overlay_cache();
            }
        } else if let Some(board) = panes.board.of_mut(&path, pane) {
            board.set_pane_camera(camera);
        }
    }
    // The Properties panel follows the selection of the focused pane.
    if is_sheet {
        app.update_selection_info();
    }
}

fn pane_zoom_percent(app: &Signex, view: &TiledPanes, n: usize) -> Option<f64> {
    let path = app.pane_document(view, n)?;
    if n == view.focused {
        if app.document_state.engines.contains_key(&path) {
            return Some(app.interaction_state.canvas.zoom_percent());
        }
        return app
            .document_state
            .pcb_board(&path)
            .map(|_| app.interaction_state.pcb_canvas.zoom_percent());
    }
    let pane = view.ids.get(n).copied().flatten();
    let panes = &app.interaction_state.tile_panes;
    panes
        .schematic
        .of(&path, pane)
        .map(|slot| slot.zoom_percent())
        .or_else(|| {
            panes
                .board
                .of(&path, pane)
                .map(|board| board.zoom_percent())
        })
}

fn sync_pane_zoom(app: &mut Signex) -> PaneOutcome {
    let view = app.tiled_pane_view().ok_or(SplitRefusal::NotTiled)?;
    let focused = app
        .pane_document(&view, view.focused)
        .ok_or(SplitRefusal::NotTiled)?;
    let (_, _, scale) = app.main_camera_of(&focused).ok_or(SplitRefusal::NoZoom)?;
    let others: Vec<PaneKey> = (0..view.tabs.len())
        .filter(|n| *n != view.focused)
        .filter_map(|n| app.pane_key(&view, n))
        .collect();
    let panes = &mut app.interaction_state.tile_panes;
    for (path, pane) in others {
        if let Some(slot) = panes.schematic.of_mut(&path, pane) {
            let size = slot.viewport_size();
            let camera = zoom_kept_centre(slot.live_camera(), (size.width, size.height), scale);
            slot.set_pane_camera(camera);
        } else if let Some(board) = panes.board.of_mut(&path, pane) {
            let size = board.viewport_size();
            let camera = zoom_kept_centre(board.live_camera(), (size.width, size.height), scale);
            board.set_pane_camera(camera);
        }
    }
    Ok(Task::none())
}
