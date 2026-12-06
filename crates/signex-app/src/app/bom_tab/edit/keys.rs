//! The keys of an open edit: Enter commits the cell and Esc cancels it, and
//! Esc closes the row menu and the Add MPN card.

use iced::keyboard::{Key, key::Named};

use super::msg::EditEvent;
use crate::app::Message;
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::state::BomStudioTab;
use crate::app::state::ProjectId;

/// What `key` does while an edit of `tab` is open; `None` when none is, or
/// the key is not one the edit takes.
pub(in crate::app::bom_tab) fn edit_key(
    project_id: ProjectId,
    tab: &BomStudioTab,
    key: Key<&str>,
) -> Option<Message> {
    let edit = &tab.edit;
    let event = match key {
        Key::Named(Named::Enter) if edit.cell.is_some() => EditEvent::Committed,
        Key::Named(Named::Escape) if edit.cell.is_some() => EditEvent::Cancelled,
        Key::Named(Named::Escape) if edit.menu.is_some() => EditEvent::MenuClosed,
        Key::Named(Named::Escape) if edit.add.is_some() => EditEvent::AddCancelled,
        _ => return None,
    };
    Some(Message::from(BomStudioMsg::Tab {
        project_id,
        event: TabEvent::Edit(event),
    }))
}
