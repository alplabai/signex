//! Change Component's pin mapping by hand (#2954): an old pin remapped to
//! another pin of the new part, or to none, re-judges the swap with the
//! edited mapping, so the comparison, the warnings and what Change applies
//! all follow it. The mapping starts as the one the swap would make by
//! number, then name; the first edit makes it the hand mapping. Tests:
//! `change_session_tests`, "Pin mapping".

use iced::Task;
use signex_engine::change_component_preview;

use super::change_component::replacement_of;
use crate::app::contracts::Message;
use crate::app::state::Signex;
use signex_types::schematic::PinMapping;

use crate::library::state::{ChangePreview, PickerMode};

impl Signex {
    /// Map old pin `old` to the new pin `new` (or to none). A pin the
    /// mapping does not list, or a new pin the part does not have, changes
    /// nothing.
    pub(super) fn remap_change_pin(&mut self, old: String, new: Option<String>) -> Task<Message> {
        remap_change_pin(self, old, new)
    }

    /// Drop the hand mapping: the pins match by number, then name, again
    /// (#3143). Without a hand mapping this changes nothing.
    pub(super) fn reset_change_pins(&mut self) -> Task<Message> {
        reset_change_pins(self)
    }

    /// Judge the swap again with `pin_map` (`None` maps by number, then
    /// name) and show it; the dialog closes when the sheet or part is gone.
    fn rejudge_change(&mut self, change: ChangePreview, pin_map: Option<PinMapping>) {
        rejudge_change(self, change, pin_map)
    }
}

fn remap_change_pin(app: &mut Signex, old: String, new: Option<String>) -> Task<Message> {
    let Some(PickerMode::ChangePreview(change)) = app.library.picker.as_ref().map(|p| &p.mode)
    else {
        return Task::none();
    };
    if let Some(window) = app.undocked_window_of_change(&change.session.target) {
        return app.run_in_window_document(window, |app| app.remap_change_pin(old, new));
    }
    let listed = change.pins.iter().any(|row| row.old == old);
    let offered = new
        .as_ref()
        .is_none_or(|key| change.pin_choices.iter().any(|c| c.key == *key));
    if !listed || !offered {
        return Task::none();
    }
    let change = (**change).clone();
    let pin_map = change
        .pin_map
        .clone()
        .unwrap_or_else(|| change.preview.mapping.clone())
        .remapped(&old, new.as_deref());
    app.rejudge_change(change, Some(pin_map));
    Task::none()
}

fn reset_change_pins(app: &mut Signex) -> Task<Message> {
    let Some(PickerMode::ChangePreview(change)) = app.library.picker.as_ref().map(|p| &p.mode)
    else {
        return Task::none();
    };
    if let Some(window) = app.undocked_window_of_change(&change.session.target) {
        return app.run_in_window_document(window, |app| app.reset_change_pins());
    }
    if change.pin_map.is_none() {
        return Task::none();
    }
    let change = (**change).clone();
    app.rejudge_change(change, None);
    Task::none()
}

fn rejudge_change(app: &mut Signex, change: ChangePreview, pin_map: Option<PinMapping>) {
    let mut replacement = replacement_of(&change.resolved);
    replacement.pin_map.clone_from(&pin_map);
    let Some(doc) = app.target_document(&change.session.target) else {
        let name = change.session.reference.clone();
        app.drop_change(&name, "the sheet or part changed");
        return;
    };
    let preview = change_component_preview(doc, change.session.target.symbol_id, &replacement);
    app.show_preview(
        change.session,
        change.resolved,
        preview,
        change.dropped,
        change.scope,
        pin_map,
        change.step,
    );
}
