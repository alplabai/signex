//! The Components panel table's keys (mockup row 52): while the pointer is
//! over the table, Up and Down move its highlight, Left and Right close and
//! open a group, and the key the active profile binds to `placement_accept`
//! places the highlighted part, the key the row menu shows beside Place
//! (#2631, #3199).

use iced::keyboard;

use super::{Claim, InputTarget};
use crate::app::{Message, Signex};
use crate::keymap::KeyStroke;
use crate::library::messages::ComponentsTableMsg;
use crate::panels::components_panel::ROW_PLACE_COMMAND;
use crate::panels::components_panel::table::NavKey;

impl Signex {
    /// Whether this stroke is the one-stroke binding of `placement_accept`.
    /// A profile that binds none, or a chord, has no such key.
    pub(super) fn is_place_key(
        &self,
        key: &keyboard::Key,
        physical_key: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> bool {
        is_place_key(self, key, physical_key, modifiers)
    }

    /// Claim a navigation or place key while the pointer is over the table
    /// with nothing open over it. A held place key places once: its
    /// repeats are swallowed.
    pub(super) fn claim_components_table(
        &self,
        target: InputTarget,
        event: &keyboard::Event,
    ) -> Claim {
        claim_components_table(self, target, event)
    }
}

fn is_place_key(
    app: &Signex,
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
) -> bool {
    let Some([hinted]) = app
        .ui_state
        .active_keymap
        .shown_sequence_for_id(ROW_PLACE_COMMAND)
    else {
        return false;
    };
    KeyStroke::from_iced(key, modifiers).as_ref() == Some(hinted)
        || KeyStroke::physical_fallback(key, physical_key, modifiers).as_ref() == Some(hinted)
}

fn claim_components_table(app: &Signex, target: InputTarget, event: &keyboard::Event) -> Claim {
    let table = &app.library.components_panel.table;
    let own_surface = matches!(target, InputTarget::Main | InputTarget::DetachedPanel);
    // A table that left the tree while hovered never sent its exit: a
    // docked panel that is closed or behind another tab gets no keys.
    let hidden = matches!(target, InputTarget::Main)
        && !app
            .document_view
            .dock
            .is_frontmost(crate::panels::PanelKind::Components);
    if !own_surface
        || hidden
        || !table.pointer_inside
        || table.popover.is_some()
        || table.drag.is_some()
        || table.resize.is_some()
        || app.library.components_panel.row_menu.is_some()
    {
        return Claim::Pass;
    }
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return Claim::Pass;
    };
    if !modifiers.is_empty() {
        return Claim::Pass;
    }
    let nav = match key.as_ref() {
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Some(NavKey::Up),
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => Some(NavKey::Down),
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => Some(NavKey::Left),
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => Some(NavKey::Right),
        _ => None,
    };
    let msg = match nav {
        Some(nav) => ComponentsTableMsg::NavKeyPressed(nav),
        None if app.is_place_key(key, *physical_key, *modifiers) => {
            let panel = &app.library.components_panel;
            if table.highlighted_line(panel.selected.as_ref()).is_none() {
                return Claim::Pass;
            }
            if *repeat {
                return Claim::Swallow;
            }
            ComponentsTableMsg::AcceptKeyPressed
        }
        None => return Claim::Pass,
    };
    Claim::consume(Message::Library(
        crate::library::LibraryMessage::ComponentsTable(msg),
    ))
}
