//! Enter in an open kit modal (`crate::kit::modal`): the modal's default
//! action, or nothing when it has none, never the keymap behind it. Esc is
//! the Esc ladder's (`OpenOverlays::kit_modals`); both read the keys the
//! modal's own spec registered, of the kit modal `PAINT_ORDER` puts in front.

use iced::keyboard;

use super::{Claim, InputTarget};
use crate::app::Signex;

impl Signex {
    /// Enter, with no modifier, while a kit modal is the frontmost overlay
    /// in the window that paints it. A kit modal under another dialog claims
    /// nothing: Enter belongs to the dialog the user sees.
    pub(super) fn claim_kit_modal(&self, target: InputTarget, event: &keyboard::Event) -> Claim {
        claim_kit_modal(self, target, event)
    }
}

fn claim_kit_modal(app: &Signex, target: InputTarget, event: &keyboard::Event) -> Claim {
    let keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(keyboard::key::Named::Enter),
        modifiers,
        ..
    } = event
    else {
        return Claim::Pass;
    };
    if !modifiers.is_empty() || !target.paints_overlay_stack() {
        return Claim::Pass;
    }
    match app.kit_modal_in_front() {
        None => Claim::Pass,
        Some(keys) => keys.enter.map_or(Claim::Swallow, Claim::consume),
    }
}
