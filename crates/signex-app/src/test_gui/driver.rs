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
use crate::app::{FileMsg, InputMsg, Message, PcbMsg, UiMsg, WindowMsg};
use crate::canvas::CanvasEvent;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::pcb_canvas::PcbCanvasMsg;
use crate::tab_bar::TabMessage;

/// How far from a board item a click still hits it, in mm.
const CLICK_TOLERANCE_MM: f64 = 0.05;

impl Scene {
    /// Send `message` and run what it starts until nothing is left.
    fn send(&mut self, message: Message) {
        self.driver
            .send(&mut self.app, message)
            .expect("the scenario step settles");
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

    /// A left click at (`x`, `y`) mm on what `window` shows: its board
    /// canvas when it shows a board (the decision the rotate key makes),
    /// else its sheet canvas.
    pub(super) fn send_click(&mut self, window: Id, x: f64, y: f64) {
        let undocked = self.undocked(window);
        let message = if self.app.window_shows_pcb(undocked) {
            let msg = PcbCanvasMsg::Clicked {
                at: signex_types::pcb::Point::new(x, y),
                tolerance_mm: CLICK_TOLERANCE_MM,
                mode: ClickMode::Replace,
            };
            match undocked {
                Some(window) => Message::Pcb(PcbMsg::CanvasInWindow { window, msg }),
                None => Message::PcbCanvas(msg),
            }
        } else {
            let event = CanvasEvent::Clicked {
                world_x: x,
                world_y: y,
            };
            match undocked {
                Some(window_id) => Message::CanvasEventInWindow { window_id, event },
                None => Message::CanvasEvent(event),
            }
        };
        self.send(message);
    }

    /// A key event from `window`, as the window's keyboard subscription
    /// delivers it.
    pub(super) fn send_key(&mut self, window: Id, event: keyboard::Event) {
        self.send(Message::Input(InputMsg::KeyInput { window, event }));
    }
}
