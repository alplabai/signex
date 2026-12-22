//! A key for the extension view that has the keyboard (#4151): asked after
//! every key the app claims itself and before the keymap. A key the view
//! uses stops there; one it leaves goes on to the keymap.

use iced::keyboard;

use super::{Claim, InputTarget, is_modifier_key};
use crate::app::Signex;
use crate::extension::KeyPress;

impl Signex {
    /// Claim a key press the extension view that has the keyboard uses.
    pub(super) fn claim_extension_view(
        &self,
        target: InputTarget,
        window: iced::window::Id,
        event: &keyboard::Event,
    ) -> Claim {
        claim_extension_view(self, target, window, event)
    }
}

fn claim_extension_view(
    app: &Signex,
    target: InputTarget,
    window: iced::window::Id,
    event: &keyboard::Event,
) -> Claim {
    let keyboard::Event::KeyPressed {
        key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return Claim::Pass;
    };
    // A bare modifier is no key; a stroke after a pending chord prefix
    // finishes that chord in the keymap.
    let chord_pending = app.ui_state.keymap_pending_target == Some(target)
        && !app.ui_state.keymap_pending_sequence.is_empty();
    if is_modifier_key(key) || chord_pending {
        return Claim::Pass;
    }
    let press = KeyPress::new(key.clone(), *modifiers).with_repeat(*repeat);
    app.extension_view_key(target, window, &press)
        .map_or(Claim::Pass, Claim::consume)
}
