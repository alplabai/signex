//! Edge pan (#2872, #3496; DECISIONS 2026-12-03): while a tool is armed or
//! a drag or move is in progress, the pointer in the band at a canvas edge,
//! or anywhere past it (over a dock panel, the tab or status bar, outside
//! the window), pans the view that way, faster further out, and what
//! follows the pointer keeps following it, held at the canvas edge. Board,
//! sheet, footprint and symbol canvases. The timer ticks only while a tick
//! would pan; the pointer listener runs only while panning is possible.

mod prefs;
mod sheet_limit;
use sheet_limit::sheet_view;
mod text_focus;
mod window_input;

#[cfg(test)]
mod off_canvas_tests;
#[cfg(test)]
mod sheet_limit_tests;
#[cfg(test)]
mod tests;

pub use prefs::{EdgePanPrefs, EdgePanSpeed};
pub use window_input::EdgePanMsg;

use iced::{Subscription, Task};

use crate::app::{Message, Signex, SymbolDocument, TabKind, Tool};
use crate::canvas::edge_pan::{band_px, edge_step};
use crate::canvas::{CanvasEvent, EdgePanLink, EdgePointer};

/// How often the view moves while the pointer stays at or past an edge.
const EDGE_PAN_TICK: std::time::Duration = std::time::Duration::from_millis(16);

/// The canvas the edge pan works on: the one the active document shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgePanSurface {
    Sheet,
    Board,
    Footprint,
    Symbol,
}

impl Signex {
    /// The timer, only while a tick would pan. It runs on while a text
    /// input has the keyboard, so each tick can probe whether it still has.
    pub(crate) fn edge_pan_subscription(&self) -> Subscription<Message> {
        if self.edge_pan_step().is_none() {
            return Subscription::none();
        }
        iced::time::every(EDGE_PAN_TICK).map(|_| Message::CanvasEvent(CanvasEvent::EdgePanTicked))
    }

    /// One tick: pan the view toward the edge the pointer is at or past,
    /// and let what follows the pointer read the point the move brought
    /// under it, held inside the canvas.
    pub(crate) fn edge_pan_ticked(&mut self) -> Task<Message> {
        let probe = text_focus::probe();
        let Some((surface, pointer, (x, y))) = self.edge_pan_motion() else {
            return probe;
        };
        let at = pointer.clamped();
        // The view moves the other way: at the right edge, what lies to the
        // right comes in.
        let (dx, dy) = (-x, -y);
        let panned = match surface {
            EdgePanSurface::Sheet => {
                let limit = self.sheet_pan_limit();
                let canvas = self.interaction_state.active_canvas_mut();
                // #3845: auto-pan stops a paper size beyond the border.
                let (dx, dy) = match limit {
                    Some(limit) => {
                        let view = sheet_view(canvas, pointer.size);
                        let (_, _, scale) = canvas.live_camera();
                        sheet_limit::limit_sheet_pan(&view, &limit, scale, (dx, dy))
                    }
                    None => (dx, dy),
                };
                if (dx, dy) == (0.0, 0.0) {
                    return probe;
                }
                canvas.pan_view(dx, dy);
                canvas.edge_pan.mark_view_moved();
                let world = canvas.screen_to_world(at);
                let zoom_pct = canvas.zoom_percent();
                let moved = self.handle_canvas_interaction_event(CanvasEvent::ViewMoved);
                let followed = self.update(Message::CanvasEvent(CanvasEvent::CursorAt {
                    x: world.x,
                    y: world.y,
                    zoom_pct,
                }));
                Task::batch([moved, followed])
            }
            EdgePanSurface::Board => {
                let canvas = &self.interaction_state.pcb_canvas;
                canvas.pan_by(dx, dy);
                canvas.edge_pan.mark_view_moved();
                let bounds = iced::Rectangle::with_size(pointer.size);
                let report = canvas.pointer_report(at, bounds);
                let moved = self.handle_canvas_interaction_event(CanvasEvent::ViewMoved);
                let followed = self.update(report);
                Task::batch([moved, followed])
            }
            EdgePanSurface::Symbol => {
                if let Some(editor) = self.active_symbol_document_mut() {
                    editor.edge_panned(dx, dy, at);
                    // The canvas replays the pointer at its next redraw.
                    self.interaction_state.symbol_edge_pan.mark_view_moved();
                }
                Task::none()
            }
            EdgePanSurface::Footprint => {
                // Its camera lives in the canvas widget, which takes the pan.
                if let Some(editor) = self.active_footprint_editor() {
                    editor.gui.state.edge_pan.owe_pan(dx, dy);
                    editor.gui.canvas_cache.clear();
                }
                Task::none()
            }
        };
        Task::batch([panned, probe])
    }

    /// The surface, the pointer and the step of the next tick; `None` while
    /// a tick would not pan. A text input with the keyboard pauses it.
    pub(crate) fn edge_pan_motion(&self) -> Option<(EdgePanSurface, EdgePointer, (f32, f32))> {
        if self.interaction_state.edge_pan_text_focused {
            return None;
        }
        self.edge_pan_step()
    }

    /// [`Self::edge_pan_motion`] before the text-input pause.
    fn edge_pan_step(&self) -> Option<(EdgePanSurface, EdgePointer, (f32, f32))> {
        let surface = self.edge_pan_armed_surface()?;
        let pointer = self.edge_pan_link(surface)?.pointer()?;
        let band = band_px();
        let step = edge_step(pointer, band, self.ui_state.edge_pan.speed.step_px(band))?;
        Some((surface, pointer, step))
    }

    /// The surface panning is possible on: the preference is on, a tool is
    /// armed or a drag is in progress there, and no dialog is over it.
    pub(crate) fn edge_pan_armed_surface(&self) -> Option<EdgePanSurface> {
        if !self.ui_state.edge_pan.enabled {
            return None;
        }
        let surface = self.edge_pan_surface()?;
        if !self.edge_pan_possible(surface) {
            return None;
        }
        // A dialog over the canvas has the pointer, even one a key opened
        // with the pointer still in the band.
        if self.dialogs_open_above_grid_snap_popover() > 0 {
            return None;
        }
        Some(surface)
    }

    /// The focus left a window: forget the pointer on every canvas the edge
    /// pan reads, so no tick pans until a canvas sees the pointer again.
    pub(crate) fn forget_edge_pan_pointers(&self) {
        self.interaction_state
            .active_canvas()
            .edge_pan
            .forget_pointer();
        self.interaction_state.pcb_canvas.edge_pan.forget_pointer();
        self.interaction_state.symbol_edge_pan.forget_pointer();
        for editor in self.document_state.footprint_editors.values() {
            editor.gui.state.edge_pan.forget_pointer();
        }
        if let Some(editor) = self.board_sketch_editor() {
            editor.gui.state.edge_pan.forget_pointer();
        }
    }

    /// The canvas the active document shows, when it is one that pans.
    pub(crate) fn edge_pan_surface(&self) -> Option<EdgePanSurface> {
        // A board in sketch mode edits through the footprint canvas.
        if self.board_sketch_editor().is_some() {
            return Some(EdgePanSurface::Footprint);
        }
        if self.has_active_schematic() {
            return Some(EdgePanSurface::Sheet);
        }
        if self.has_active_pcb() {
            return Some(EdgePanSurface::Board);
        }
        let tab = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)?;
        match &tab.kind {
            TabKind::SymbolEditor(_) => Some(EdgePanSurface::Symbol),
            TabKind::FootprintEditor(_) => Some(EdgePanSurface::Footprint),
            _ => None,
        }
    }

    /// Where that canvas last saw the pointer.
    pub(crate) fn edge_pan_link(&self, surface: EdgePanSurface) -> Option<&EdgePanLink> {
        match surface {
            EdgePanSurface::Sheet => Some(&self.interaction_state.active_canvas().edge_pan),
            EdgePanSurface::Board => Some(&self.interaction_state.pcb_canvas.edge_pan),
            EdgePanSurface::Symbol => self
                .active_symbol_document()
                .map(|_| &self.interaction_state.symbol_edge_pan),
            EdgePanSurface::Footprint => self
                .active_footprint_editor()
                .map(|e| &e.gui.state.edge_pan),
        }
    }

    /// A tool is armed, or a drag or move is in progress, on `surface`. A
    /// drag ends with a release seen anywhere, the canvas's or not.
    fn edge_pan_possible(&self, surface: EdgePanSurface) -> bool {
        match surface {
            EdgePanSurface::Sheet => {
                let interaction = &self.interaction_state;
                let canvas = interaction.active_canvas();
                interaction.current_tool != Tool::Select
                    || interaction.pending_power.is_some()
                    || interaction.placement.is_some()
                    || self.ui_state.move_pick.is_some()
                    || canvas.move_behaviour.get().is_some()
                    || canvas.edge_pan.is_dragging()
            }
            EdgePanSurface::Board => {
                let canvas = &self.interaction_state.pcb_canvas;
                let dragging = canvas.is_carrying() || canvas.is_marqueeing();
                canvas.is_clicks_only() || canvas.edge_pan.drag_held(dragging)
            }
            EdgePanSurface::Symbol => self
                .active_symbol_document()
                .is_some_and(SymbolDocument::edge_pan_armed),
            EdgePanSurface::Footprint => self
                .active_footprint_editor()
                .is_some_and(|editor| editor.gui.state.edge_pan_armed()),
        }
    }

    /// The symbol editor of the active tab (not its pin table).
    fn active_symbol_document(&self) -> Option<&SymbolDocument> {
        let tab = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)?;
        match &tab.kind {
            TabKind::SymbolEditor(path) => self.document_state.symbol_editors.get(path),
            _ => None,
        }
    }

    fn active_symbol_document_mut(&mut self) -> Option<&mut SymbolDocument> {
        let tab = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)?;
        let path = match &tab.kind {
            TabKind::SymbolEditor(path) => path.clone(),
            _ => return None,
        };
        self.document_state.symbol_editors.get_mut(&path)
    }
}
