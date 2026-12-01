//! The GUI adapter's scenario driver (ADR-0006, "Testing through the
//! ports"; #2966). A GUI-tier test builds its start state and acts on it
//! the way a person does: it opens documents, undocks them, picks tools
//! and presses keys in a window, and reads what a person could observe.
//!
//! Two layers (Farley):
//! - the scenario DSL, the [`Scene`] verbs in domain words (`open_board`,
//!   `undock`, `start_wire_run`, `hold_shift_space`), split by concern
//!   into `scene`, `gestures`, `keys` and `observe`;
//! - the driver beneath it (`driver`), the only code that builds a
//!   `Message`, addresses a gesture to a window and runs every task a
//!   message returns until nothing is left.
//!
//! Field reads live only in `observe`. Field writes live only in
//! [`Scene::new`], and only for the host answers listed there.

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
    /// A freshly started app with no document open, its main window
    /// mapped, the first-run tour closed and the built-in keymap active.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("the scene's temporary folder");
        // `Signex::new` already holds the main window's id: the boot that
        // opens the window minted it, so no host answer is needed for it.
        let mut app = Box::new(Signex::new().0);
        // Host answers (the allowlist; nothing else is written here):
        // - headless IO: dialogs answer nothing, launches and commits are
        //   refused, as in the test adapter;
        app.ui_state.io = crate::io_ports::IoPorts::headless(Default::default());
        // - the first-run tour: a fresh process opens it, and its rung
        //   takes every Esc a scenario sends.
        app.ui_state.first_run_tour_open = false;
        // - window ids: the driver answers each window open with the id
        //   the app minted (`TaskDriver`'s window answers).
        let scene = Self {
            app,
            driver: TaskDriver::new(),
            dir,
        };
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
    /// on driving the app itself.
    pub fn into_parts(self) -> (Signex, tempfile::TempDir) {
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
