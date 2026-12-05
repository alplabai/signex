//! The GUI adapter's scenario driver (ADR-0006, "Testing through the
//! ports"; #2966). A GUI-tier test builds its start state and acts on it
//! the way a person does: it opens documents, undocks them, picks tools
//! and presses keys in a window, and reads what a person could observe.
//!
//! Two layers (Farley):
//! - the scenario DSL, the [`Scene`] verbs in domain words (`open_board`,
//!   `undock`, `start_wire_run`, `press_shift_space`), split by concern
//!   into `scene`, `gestures`, `keys` and `observe`;
//! - the driver beneath it (`driver`), the only code that builds a
//!   `Message`, addresses a gesture to a window and runs every task a
//!   message returns until nothing is left.
//!
//! Field reads live only in `observe`. The one field write is the host
//! answer in [`Scene::new`].

mod driver;
mod gestures;
mod keys;
mod observe;
mod scene;

use std::path::PathBuf;

use crate::app::Signex;
use crate::task_driver::TaskDriver;

/// One app, the folder its documents live in, and the driver that settles
/// every message sent to it.
pub struct Scene {
    app: Box<Signex>,
    driver: TaskDriver,
    dir: tempfile::TempDir,
}

impl Scene {
    /// A freshly started app with no document open, its boot settled (the
    /// main window opened and reported), the first-run tour closed and the
    /// built-in keymap active.
    ///
    /// The keymap and the tour's "seen" flag come from the process's
    /// redirected config root, which every test in one process shares:
    /// nextest gives each test its own process; under plain `cargo test` a
    /// test that writes keymap or prefs files can fail this constructor.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("the scene's temporary folder");
        let (app, boot) = Signex::new();
        let mut app = Box::new(app);
        // The one host answer written here (the allowlist): headless IO, so
        // dialogs answer nothing and launches and commits are refused, as in
        // the test adapter. Window ids, sizes and the main window's opening
        // are answered by `TaskDriver` as the runtime would.
        app.ui_state.io = crate::io_ports::IoPorts::headless(Default::default());
        let mut scene = Self {
            app,
            driver: TaskDriver::new(),
            dir,
        };
        scene.settle_boot(boot);
        // A fresh process opens the first-run tour, and its rung takes every
        // Esc a scenario sends; close it as its own close button does.
        scene.send_dismiss_tour();
        assert_eq!(
            scene.keymap_profile(),
            "signex_standard",
            "the scenarios' keys are the built-in profile's"
        );
        assert!(
            scene.nothing_claims_escape(),
            "nothing else may claim the Escs a scenario sends"
        );
        scene
    }

    /// The app and the folder its documents live in, for a test that goes
    /// on driving the app itself. Migration only: it lets a test file adopt
    /// the scene builder before its bodies move to the DSL (ADR-0006, no
    /// bulk rewrite); a new test stays on the [`Scene`] verbs.
    #[cfg(test)]
    pub(crate) fn into_parts(self) -> (Signex, tempfile::TempDir) {
        (*self.app, self.dir)
    }

    /// Where a document named `name` lives.
    fn path_of(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}
