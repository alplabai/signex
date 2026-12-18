//! Tab, Shift+Tab and Esc on the Grid Properties preview labels (#2601),
//! in the window that shows the dialog: its own window once detached, else
//! the main window and the undocked tabs.

use iced::keyboard;

use super::InputTarget;
use crate::app::state::ModalId;
use crate::app::{GridPropertiesMsg, Message, Signex};

impl Signex {
    /// The preview label message a key press means while Grid Properties is
    /// open in `target`; `None` when the dialog is not there or the key is
    /// not the labels' (`GridPropertiesState::preview_key_message`).
    pub(super) fn grid_properties_preview_key(
        &self,
        target: InputTarget,
        event: &keyboard::Event,
    ) -> Option<Message> {
        grid_properties_preview_key(self, target, event)
    }
}

fn grid_properties_preview_key(
    app: &Signex,
    target: InputTarget,
    event: &keyboard::Event,
) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let state = app.ui_state.grid_properties.as_ref()?;
    let shown_here = if app.modal_detached(ModalId::GridProperties) {
        target == InputTarget::DetachedModal(ModalId::GridProperties)
    } else {
        target.paints_overlay_stack()
    };
    if !shown_here {
        return None;
    }
    state
        .preview_key_message(key, *modifiers)
        .map(|m| Message::GridProperties(GridPropertiesMsg::PreviewLabelEdited(m)))
}
