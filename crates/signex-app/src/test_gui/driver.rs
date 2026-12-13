//! The driver: the only code of the scenario layer that builds a `Message`.
//! Each gesture is addressed to a window, and the driver picks the message
//! that window's own widget sends: the main window's, or the undocked
//! window's, which carries the window's id. Every message goes through
//! `Signex::update`, and every task it returns is run until nothing is left.

use std::path::PathBuf;

use iced::keyboard;
use iced::window::Id;
use pcb_geom::ClickMode;

use super::Scene;
use crate::app::view::overlay_id::{scope_canvas_message, scope_pcb_canvas_message};
use crate::app::{FileMsg, InputMsg, Message, OverlayMsg, UiMsg, WindowMsg};
use crate::canvas::CanvasEvent;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::pcb_canvas::PcbCanvasMsg;
use crate::tab_bar::TabMessage;

/// How far from a board item a click still hits it, in mm.
const CLICK_TOLERANCE_MM: f64 = 0.05;

/// The window actions a scenario step may leave unanswered: focus, placement
/// (a tiled window is un-maximized, resized and moved) and chrome (the
/// rounded-corner hook runs on the native window). None of them answers the
/// step anything.
const ALLOWED_WINDOW_DROPS: &[&str] = &["GainFocus", "Maximize", "Resize", "Move", "Run"];

/// Fail when a step's dropped window actions include one outside
/// [`ALLOWED_WINDOW_DROPS`].
fn assert_drops_allowed(step_drops: &[&'static str]) {
    let unexpected: Vec<&str> = (step_drops.iter().copied())
        .filter(|name| !ALLOWED_WINDOW_DROPS.contains(name))
        .collect();
    assert!(
        unexpected.is_empty(),
        "the step depends on window actions a headless run drops: {unexpected:?}"
    );
}

impl Scene {
    /// Send `message` and run what it starts until nothing is left.
    ///
    /// `TaskDriver` drops the window actions it has no headless answer for
    /// and names each one. Opening a window always asks for focus, placement
    /// or chrome, so those may drop; any other drop (a query whose answer
    /// the step waits for) fails the step, which would pass here but not in
    /// a real window (#3416).
    fn send(&mut self, message: Message) {
        let before = self.driver.dropped_window_action_names().len();
        self.driver
            .send(&mut self.app, message)
            .expect("the scenario step settles");
        assert_drops_allowed(&self.driver.dropped_window_action_names()[before..]);
    }

    /// Run the boot task `Signex::new` returned, as the runtime does at
    /// start: the main window opens and reports itself.
    pub(super) fn settle_boot(&mut self, boot: iced::Task<Message>) {
        self.driver
            .settle(&mut self.app, boot)
            .expect("the boot settles");
    }

    /// The first-run tour's close button.
    pub(super) fn send_dismiss_tour(&mut self) {
        self.send(Message::Overlay(OverlayMsg::DismissFirstRunTour));
    }

    /// The undocked window `window` is (`None`: the main window).
    pub(super) fn undocked(&self, window: Id) -> Option<Id> {
        (window != self.main_window()).then_some(window)
    }

    /// File ▸ Open answered with `path`.
    pub(super) fn send_open(&mut self, path: PathBuf) {
        self.send(Message::File(FileMsg::Opened(Some(path))));
    }

    /// The ↗ button of the main window's tab at `index`.
    pub(super) fn send_undock(&mut self, index: usize) {
        self.send(Message::Window(WindowMsg::UndockTab(index)));
    }

    /// A click on the main window's tab at `index`.
    pub(super) fn send_tab_select(&mut self, index: usize) {
        let window_id = self.main_window();
        self.send(Message::Tab {
            window_id,
            msg: TabMessage::Select(index),
        });
    }

    /// The menu row of command `id` in `window`'s menu bar.
    pub(super) fn send_menu(&mut self, window: Id, id: &str) {
        let msg = MenuMessage::Command(AppCommandId::new(id).expect("a catalog id"));
        let message = match self.undocked(window) {
            Some(window) => Message::Ui(UiMsg::MenuInWindow { window, msg }),
            None => Message::Menu(msg),
        };
        self.send(message);
    }

    /// A left click at (`x`, `y`) mm on the canvas `window` shows, chosen
    /// as the view chooses it and remapped for an undocked window by the
    /// same `scope_*` functions the view maps that canvas with.
    pub(super) fn send_click(&mut self, window: Id, x: f64, y: f64) {
        let message = if self.app.window_shows_sheet(window) {
            let event = CanvasEvent::Clicked {
                world_x: x,
                world_y: y,
            };
            self.scoped(window, Message::CanvasEvent(event), scope_canvas_message)
        } else {
            self.assert_board_canvas_shown(window);
            let msg = PcbCanvasMsg::Clicked {
                at: signex_types::pcb::Point::new(x, y),
                tolerance_mm: CLICK_TOLERANCE_MM,
                mode: ClickMode::Replace,
            };
            self.scoped(window, Message::PcbCanvas(msg), scope_pcb_canvas_message)
        };
        self.send(message);
    }

    /// `message` as `window`'s canvas emits it: unchanged in the main
    /// window, remapped by `scope` in an undocked one.
    fn scoped(&self, window: Id, message: Message, scope: fn(Id, Message) -> Message) -> Message {
        match self.undocked(window) {
            Some(window) => scope(window, message),
            None => message,
        }
    }

    /// The view's next choices after a sheet: a board in sketch or 3D mode
    /// (main window only) shows no board canvas, so no board click exists.
    fn assert_board_canvas_shown(&self, window: Id) {
        let main = self.undocked(window).is_none();
        assert!(
            !(main && self.app.board_sketch_in_view().is_some()),
            "the board is in sketch mode: no board canvas to click"
        );
        assert!(
            !(main && self.app.board_3d_in_view().is_some()),
            "the board is in 3D: no board canvas to click"
        );
        assert!(
            self.app.pcb_for_window(window).is_some(),
            "the window shows no canvas to click"
        );
    }

    /// A key event from `window`, as the window's keyboard subscription
    /// delivers it.
    pub(super) fn send_key(&mut self, window: Id, event: keyboard::Event) {
        self.send(Message::Input(InputMsg::KeyInput { window, event }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_placement_and_chrome_drops_pass_a_step() {
        assert_drops_allowed(&["GainFocus", "Maximize", "Resize", "Move", "Run"]);
        assert_drops_allowed(&[]);
    }

    /// A dropped query leaves the step waiting for an answer a real window
    /// gives, so the step fails headless too (#3416).
    #[test]
    #[should_panic(expected = "GetPosition")]
    fn a_dropped_query_fails_the_step() {
        assert_drops_allowed(&["GainFocus", "GetPosition"]);
    }

    /// The same through a real step: the main window's settle timer fires,
    /// the app reads the window's position, the headless run drops that
    /// query, and `send` fails the step.
    #[test]
    #[should_panic(expected = "GetPosition")]
    fn a_step_whose_window_read_is_dropped_fails() {
        let mut scene = Scene::new();
        let main = scene.main_window();
        scene.send(Message::Window(WindowMsg::WindowGeometrySettled(main)));
    }

    /// An undock asks for focus only; its step passes with the check on. A
    /// second sheet stays for the main window to show, as in every undock
    /// scenario.
    #[test]
    fn an_undock_step_drops_only_allowed_actions() {
        let mut scene = Scene::new();
        let path = scene.open_empty_sheet("a.snxsch");
        scene.open_empty_sheet("b.snxsch");
        let before = scene.driver.dropped_window_action_names().len();
        scene.undock(&path);
        let step = &scene.driver.dropped_window_action_names()[before..];
        assert!(
            step.contains(&"GainFocus"),
            "the undock asked for focus: {step:?}"
        );
    }
}
