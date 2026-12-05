//! Pointer and menu gestures, each addressed to a window: a click on what
//! that window shows, a row of that window's menu bar, and the runs they
//! open.

use iced::window::Id;

use super::Scene;

/// Where a wire run starts when the scenario does not say: a point on
/// the 2.54 mm grid, clear of anything a default sheet holds.
const WIRE_RUN_START_MM: (f64, f64) = (25.4, 25.4);

impl Scene {
    /// A left click at (`x`, `y`) mm in `window`.
    pub fn click(&mut self, window: Id, x: f64, y: f64) {
        self.send_click(window, x, y);
    }

    /// Run command `id` from `window`'s menu bar.
    pub fn menu(&mut self, window: Id, id: &str) {
        self.send_menu(window, id);
    }

    /// Select everything the document in `window` holds.
    pub fn select_all(&mut self, window: Id) {
        self.menu(window, "select_all");
    }

    /// Pick the Wire tool from `window`'s menu and click once on its sheet:
    /// the run's first point is placed.
    pub fn start_wire_run(&mut self, window: Id) {
        self.menu(window, "place_wire");
        let (x, y) = WIRE_RUN_START_MM;
        self.click(window, x, y);
    }

    /// Pick the Track tool from `window`'s menu and click once at (`x`,
    /// `y`) mm on its board: the run's first point is placed.
    pub fn start_track_run(&mut self, window: Id, x: f64, y: f64) {
        self.menu(window, "place_board_track");
        self.click(window, x, y);
    }
}
