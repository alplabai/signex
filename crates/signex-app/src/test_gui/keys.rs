//! Keys pressed in a window, as the window's keyboard subscription
//! delivers them: the first press of a key, then the auto-repeats the OS
//! sends while it is held.

use iced::keyboard::{self, Key, Modifiers, key::Code, key::Named, key::Physical};
use iced::window::Id;

use super::Scene;

impl Scene {
    /// Press Shift+Space in `window`.
    pub fn press_shift_space(&mut self, window: Id) {
        self.send_key(window, shift_space(false));
    }

    /// One auto-repeat of Shift+Space held down in `window`.
    pub fn repeat_shift_space(&mut self, window: Id) {
        self.send_key(window, shift_space(true));
    }
}

fn shift_space(repeat: bool) -> keyboard::Event {
    let key = Key::Named(Named::Space);
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(Code::Space),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::SHIFT,
        text: None,
        repeat,
    }
}
