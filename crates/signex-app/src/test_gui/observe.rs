//! Observations: what a person could see, as plain values. These are the
//! only reads of the app's fields in the scenario layer, so a field that
//! moves is followed here, never in a test.
//!
//! Two reads still go to `interaction_state` (the corner rule, a window's
//! sheet selection): no projection a person reads exposes the whole value
//! yet (the status bar's corner note is text), so they read the model and
//! move to that projection once one exists.

use std::path::{Path, PathBuf};

use iced::window::Id;
use signex_types::corner::CornerRule;
use uuid::Uuid;

use super::Scene;

impl Scene {
    /// The main window.
    pub fn main_window(&self) -> Id {
        self.app.ui_state.main_window_id.expect("the main window")
    }

    /// The id of the active keymap profile.
    pub fn keymap_profile(&self) -> &str {
        self.app.ui_state.keymap_profiles.active_profile_id()
    }

    /// Whether an Esc now reaches the canvas, no overlay taking it first.
    pub fn nothing_claims_escape(&self) -> bool {
        self.app.escape_overlay_message().is_none()
    }

    /// The corner rule a wire run bends by (the status bar's corner note
    /// shows its mode).
    pub fn corner_rule(&self) -> CornerRule {
        self.app.interaction_state.corner_rule
    }

    /// The corner rule a board track run bends by (#3495).
    pub fn board_corner_rule(&self) -> CornerRule {
        self.app.interaction_state.board_corner_rule()
    }

    /// Whether a wire or bus run is open: its first point is placed.
    pub fn is_drawing_wire_run(&self) -> bool {
        self.app.is_drawing_wire_run()
    }

    /// Whether a board track run is open on the board `window` shows.
    pub fn is_routing_board_track_in(&self, window: Id) -> bool {
        self.app.is_routing_board_track_in(self.undocked(window))
    }

    /// Whether `window` shows a board.
    pub fn window_shows_pcb(&self, window: Id) -> bool {
        self.app.window_shows_pcb(self.undocked(window))
    }

    /// How many items the sheet in `window` has selected.
    pub fn sheet_selection_len(&self, window: Id) -> usize {
        let canvas = &self.app.interaction_state;
        canvas.canvas_for_window(window).selected.len()
    }

    /// The path of the document the main window shows.
    pub fn shown_in_main(&self) -> Option<PathBuf> {
        self.app.active_tab_path()
    }

    /// The rotation of footprint `footprint` on the board at `board`.
    pub fn footprint_rotation(&self, board: &Path, footprint: Uuid) -> f64 {
        let board = self.app.document_state.pcb_board(board).expect("board");
        (board.footprints.iter())
            .find(|f| f.uuid == footprint)
            .expect("the footprint")
            .rotation
    }

    /// The rotation of symbol `symbol` on the sheet at `sheet`.
    pub fn symbol_rotation(&self, sheet: &Path, symbol: Uuid) -> f64 {
        let engine = &self.app.document_state.engines[sheet];
        (engine.document().symbols.iter())
            .find(|s| s.uuid == symbol)
            .expect("the symbol")
            .rotation
    }

    /// The index of the main window's tab showing `path`.
    pub(super) fn tab_index(&self, path: &Path) -> usize {
        (self.app.document_state.tabs.iter())
            .position(|tab| tab.path == path)
            .expect("an open tab")
    }

    /// Every secondary window (the windows map never holds the main one).
    pub(super) fn other_windows(&self) -> Vec<Id> {
        self.app.ui_state.windows.keys().copied().collect()
    }
}
