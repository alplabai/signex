//! The BOM Studio tab's keys (mockup row 113, decided 2026-12-06): up and
//! down move the selected line, Enter or Space shows or hides its parts,
//! Ctrl+F (Cmd+F) takes the filter box, and Esc clears the filter.

use iced::keyboard::{self, Key, key::Named};

use super::msg::{BomStudioMsg, TabEvent};
use crate::app::{Message, Signex};

impl Signex {
    /// What `event` does on the BOM Studio tab shown in `window`; `None`
    /// when no such tab is shown there or the key is not one of its own. An
    /// open overlay takes Esc first, and a text box that has the keyboard
    /// takes the keys it types with before they get here.
    pub(crate) fn bom_studio_key(
        &self,
        window: iced::window::Id,
        event: &keyboard::Event,
    ) -> Option<Message> {
        bom_studio_key(self, window, event)
    }
}

fn bom_studio_key(
    app: &Signex,
    window: iced::window::Id,
    event: &keyboard::Event,
) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let shown = app
        .document_state
        .tab_shown_in_window(window, &app.ui_state)?;
    let project_id = shown.kind.as_bom_studio()?;
    let tab = app.document_view.bom_studio_tabs.get(&project_id)?;
    // A dialog or menu over the tab takes its keys first.
    if app.escape_overlay_message().is_some() {
        return None;
    }
    // An open edit takes its own keys first.
    if let Some(message) = super::edit::edit_key(project_id, tab, key.as_ref()) {
        return Some(message);
    }
    let send = |event| Some(Message::from(BomStudioMsg::Tab { project_id, event }));
    let plain = modifiers.is_empty();
    match key.as_ref() {
        Key::Named(Named::ArrowDown) if plain => send(TabEvent::SelectionMoved { down: true }),
        Key::Named(Named::ArrowUp) if plain => send(TabEvent::SelectionMoved { down: false }),
        Key::Named(Named::Enter | Named::Space) if plain => send(TabEvent::SelectionToggled),
        Key::Named(Named::Escape) if plain && tab.has_filter() => send(TabEvent::FilterCleared),
        Key::Character(c)
            if c.eq_ignore_ascii_case("f")
                && modifiers.command()
                && !modifiers.shift()
                && !modifiers.alt() =>
        {
            send(TabEvent::FilterFocusRequested)
        }
        _ => None,
    }
}
