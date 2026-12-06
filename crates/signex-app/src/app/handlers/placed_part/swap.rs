//! Swap Selected Part (#1297): the Components panel's row menu opens Change
//! Component on the one selected placed part with the row it was opened on
//! already picked, so Next shows the comparison at once.

use iced::Task;
use uuid::Uuid;

use super::change_session::hidden_rows;
use crate::app::contracts::Message;
use crate::app::state::Signex;
use crate::library::state::{ChangeFilters, PickerMode};

impl Signex {
    /// Open Change Component on the selected placed part and pick `row_id`.
    /// Nothing happens unless exactly one non-power part is selected, as
    /// the menu entry is greyed then.
    pub(crate) fn swap_selected_part_with(&mut self, row_id: Uuid) -> Task<Message> {
        let Some(part) = self.selected_placed_part() else {
            return Task::none();
        };
        let opened = self.start_change_component(part);
        let is_open = matches!(
            self.library.picker.as_ref().map(|p| &p.mode),
            Some(PickerMode::ChangeComponent(_))
        );
        if !is_open {
            return opened;
        }
        self.list_swap_row(row_id);
        Task::batch([opened, self.click_change_row(row_id)])
    }

    /// The picked row is the user's choice, so the dialog's chips must not
    /// hide it: with the row hidden they are switched off.
    fn list_swap_row(&mut self, row_id: Uuid) {
        let libs = &self.library.open_libraries;
        let registry = &self.library.template_registry;
        let Some(picker) = self.library.picker.as_mut() else {
            return;
        };
        let PickerMode::ChangeComponent(session) = &mut picker.mode else {
            return;
        };
        if !session.hidden.contains(&row_id) {
            return;
        }
        session.filters = ChangeFilters {
            same_symbol: false,
            same_value: false,
            in_stock: false,
        };
        session.hidden = hidden_rows(libs, registry, &session.placed, session.filters);
    }
}
