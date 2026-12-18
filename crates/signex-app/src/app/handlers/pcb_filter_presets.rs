//! The board Selection Filter's saved presets (#2383): the schematic's
//! preset mechanism (`active_bar::presets`) keyed on the board's kinds,
//! kept in `prefs.json` under its own key. Add saves the chips that are on;
//! a click on a preset makes its kinds the filter and selects it for
//! editing, so each chip click then changes it in place (#2873).

use iced::Task;
use pcb_geom::PickKind;

use crate::active_bar::presets::{self, PresetClick};
use crate::app::{Message, Signex};

impl Signex {
    pub(super) fn add_pcb_filter_preset(&mut self) -> Task<Message> {
        add_pcb_filter_preset(self)
    }

    /// A click on a preset: its kinds become the filter and it is selected
    /// for editing; on the selected one, editing ends and the filter stays.
    pub(super) fn click_pcb_filter_preset(&mut self, idx: usize) {
        click_pcb_filter_preset(self, idx)
    }

    /// A kind chip: the kind turns on or off, and the preset selected for
    /// editing takes the change.
    pub(super) fn toggle_pcb_filter_kind(&mut self, kind: PickKind) -> Task<Message> {
        toggle_pcb_filter_kind(self, kind)
    }

    /// `All - On`, All or None: every kind on (`true`) or off. Editing a
    /// preset ends; the preset keeps its kinds.
    pub(super) fn set_all_pcb_filter_kinds(&mut self, on: bool) {
        set_all_pcb_filter_kinds(self, on)
    }

    pub(super) fn rename_pcb_filter_preset(&mut self, idx: usize, name: String) -> Task<Message> {
        rename_pcb_filter_preset(self, idx, name)
    }

    pub(super) fn remove_pcb_filter_preset(&mut self, idx: usize) -> Task<Message> {
        remove_pcb_filter_preset(self, idx)
    }

    fn persist_pcb_filter_presets(&self) -> Task<Message> {
        persist_pcb_filter_presets(self)
    }
}

fn add_pcb_filter_preset(app: &mut Signex) -> Task<Message> {
    let ui = &mut app.ui_state;
    let filter = &ui.pcb_pick_filter;
    let Some(idx) = presets::add(&mut ui.pcb_filter_presets, |kind| filter.is_on(kind)) else {
        return Task::none();
    };
    ui.pcb_filter_preset_editing = Some(idx);
    app.persist_pcb_filter_presets()
}

fn click_pcb_filter_preset(app: &mut Signex, idx: usize) {
    let ui = &mut app.ui_state;
    let len = ui.pcb_filter_presets.len();
    let clicked = presets::click(&mut ui.pcb_filter_preset_editing, idx, len);
    if clicked != Some(PresetClick::Selected) {
        return;
    }
    let kinds = ui.pcb_filter_presets[idx].filters.iter().copied();
    ui.pcb_pick_filter.set_on_kinds(kinds);
    app.refresh_pcb_highlight();
}

fn toggle_pcb_filter_kind(app: &mut Signex, kind: PickKind) -> Task<Message> {
    app.ui_state.pcb_pick_filter.toggle(kind);
    app.refresh_pcb_highlight();
    let ui = &mut app.ui_state;
    let Some(idx) = ui.pcb_filter_preset_editing else {
        return Task::none();
    };
    let filter = &ui.pcb_pick_filter;
    if !presets::capture(&mut ui.pcb_filter_presets, idx, |k| filter.is_on(k)) {
        return Task::none();
    }
    app.persist_pcb_filter_presets()
}

fn set_all_pcb_filter_kinds(app: &mut Signex, on: bool) {
    app.ui_state.pcb_pick_filter.set_all(on);
    app.ui_state.pcb_filter_preset_editing = None;
    app.refresh_pcb_highlight();
}

fn rename_pcb_filter_preset(app: &mut Signex, idx: usize, name: String) -> Task<Message> {
    if !presets::rename(&mut app.ui_state.pcb_filter_presets, idx, name) {
        return Task::none();
    }
    app.persist_pcb_filter_presets()
}

fn remove_pcb_filter_preset(app: &mut Signex, idx: usize) -> Task<Message> {
    let ui = &mut app.ui_state;
    if !presets::remove(&mut ui.pcb_filter_presets, idx) {
        return Task::none();
    }
    ui.pcb_filter_preset_editing = presets::edited_after_removal(ui.pcb_filter_preset_editing, idx);
    app.persist_pcb_filter_presets()
}

fn persist_pcb_filter_presets(app: &Signex) -> Task<Message> {
    let saved = app.ui_state.pcb_filter_presets.clone();
    let key = crate::fonts::BOARD_FILTER_PRESETS;
    crate::fonts::background_pref_write(key, move || {
        crate::fonts::write_filter_presets(key, &saved)
    })
}

#[cfg(test)]
#[path = "pcb_filter_presets_tests.rs"]
mod tests;
