//! The Variant Manager tab's key: Esc drops the value being typed, as in the
//! BOM Studio's cells (`bom_tab/edit/keys.rs`). A text box that has the
//! keyboard takes the first Esc itself, to leave the box.

use iced::keyboard::{self, Key, key::Named};

use super::super::ProjectTabMsg;
use super::super::general::tab_message;
use super::VariantManagerMsg;
use crate::app::{Message, Signex};

impl Signex {
    /// What `event` does on the Variant Manager shown in `window`; `None`
    /// when none is shown there, no value is being typed, or the key is not
    /// Esc. An open overlay takes Esc first.
    pub(crate) fn variant_manager_key(
        &self,
        window: iced::window::Id,
        event: &keyboard::Event,
    ) -> Option<Message> {
        variant_manager_key(self, window, event)
    }
}

fn variant_manager_key(
    app: &Signex,
    window: iced::window::Id,
    event: &keyboard::Event,
) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if !modifiers.is_empty() || !matches!(key.as_ref(), Key::Named(Named::Escape)) {
        return None;
    }
    let shown = (app.document_state).tab_shown_in_window(window, &app.ui_state)?;
    let project_id = shown.kind.as_variant_manager()?;
    let tab = app.document_view.project_tabs.get(&project_id)?;
    tab.variant_manager.draft.as_ref()?;
    if app.escape_overlay_message().is_some() {
        return None;
    }
    Some(tab_message(ProjectTabMsg::VariantManager {
        project_id,
        msg: VariantManagerMsg::OverrideCancelled,
    }))
}
