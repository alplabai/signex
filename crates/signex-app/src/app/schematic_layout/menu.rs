//! The menu bar rows of the schematic layout slice (#3666): Design ▸
//! Schematic Layout Rules…, its Draw Keepout, Design ▸ Modules ▸ New Module
//! from Selection and View ▸ Show Sheet Keepouts. Each sends the message
//! its canvas or panel row sends, so every surface takes one path.

use iced::Task;

use super::state::{LayoutRulesMsg, LayoutSection, ModulesMsg};
use crate::app::{EditMsg, ErcMsg, Message, Signex};
use crate::menu_bar::MenuMessage;

/// The message a menu bar row of the slice stands for.
pub(crate) fn menu_row_message(row: &MenuMessage) -> Option<Message> {
    let layout = |msg| Some(Message::Erc(ErcMsg::Layout(msg)));
    match row {
        MenuMessage::ToggleSheetKeepouts => layout(LayoutRulesMsg::KeepoutsToggled),
        MenuMessage::OpenSchematicLayoutRules => layout(LayoutRulesMsg::PageOpened {
            section: LayoutSection::NetPolicies,
            focus: None,
        }),
        MenuMessage::DrawSheetKeepout => layout(LayoutRulesMsg::DrawKeepoutRequested),
        MenuMessage::NewModuleFromSelection => Some(Message::Edit(EditMsg::Modules(
            ModulesMsg::NewFromSelectionRequested,
        ))),
        _ => None,
    }
}

impl Signex {
    /// A menu bar row of the slice, run as its message.
    pub(crate) fn handle_schematic_layout_menu(&mut self, row: &MenuMessage) -> Task<Message> {
        match menu_row_message(row) {
            Some(message) => self.update(message),
            None => Task::none(),
        }
    }
}
