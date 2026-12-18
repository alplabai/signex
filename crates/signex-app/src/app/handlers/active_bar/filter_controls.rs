use iced::Task;

use super::super::super::*;
use crate::active_bar::SelectionFilter;
use crate::active_bar::presets::{self, PresetClick};
use crate::panels::SchFilterMsg;

impl Signex {
    /// A kind chip: the kind turns on or off, and the preset selected for
    /// editing takes the change (#2873).
    pub(crate) fn handle_active_bar_filter_toggle(
        &mut self,
        filter: SelectionFilter,
    ) -> Task<Message> {
        handle_active_bar_filter_toggle(self, filter)
    }

    pub(crate) fn handle_active_bar_all_filters_toggle(&mut self) -> Task<Message> {
        handle_active_bar_all_filters_toggle(self)
    }

    /// Turn every selection-filter category on (`all`) or off.
    pub(crate) fn set_all_selection_filters(&mut self, all: bool) -> Task<Message> {
        set_all_selection_filters(self, all)
    }

    /// Make `filters` the active selection filter set: the
    /// `set_selection_filters` command (#2417), All and None. Editing a
    /// preset ends: the set replaces the filter, not the preset (#2873).
    pub(crate) fn set_selection_filters(
        &mut self,
        filters: std::collections::HashSet<SelectionFilter>,
    ) -> Task<Message> {
        set_selection_filters(self, filters)
    }

    /// A message of the Filter panel on a schematic tab (#2417, Graphite
    /// mockup #55; SCH Filter retired into it by mockup rows 40 and 55): the
    /// Active Bar dropdown's handlers, so the panel and the dropdown edit one
    /// filter and one preset list.
    pub(crate) fn handle_sch_filter(&mut self, msg: SchFilterMsg) -> Task<Message> {
        handle_sch_filter(self, msg)
    }

    /// Save current, from the Filter panel or the Active Bar's Filter dropdown: a
    /// new preset holding the kinds that are on, selected for editing.
    /// Nothing at the preset limit.
    pub(crate) fn handle_save_current_filter_preset(&mut self) -> Task<Message> {
        handle_save_current_filter_preset(self)
    }

    /// A click on a preset chip (the Filter panel, the Active Bar dropdown, the
    /// `apply_selection_filter_preset` command): its kinds become the filter
    /// and it is selected for editing; a click on the selected one ends
    /// editing and leaves the filter as it is (#2873).
    pub(crate) fn handle_click_custom_filter_preset(&mut self, idx: usize) -> Task<Message> {
        handle_click_custom_filter_preset(self, idx)
    }

    /// A new preset with every kind on, focused for editing.
    pub(crate) fn handle_add_custom_filter_preset(&mut self) -> Task<Message> {
        handle_add_custom_filter_preset(self)
    }

    pub(crate) fn handle_remove_custom_filter_preset(&mut self, idx: usize) -> Task<Message> {
        let state = &mut self.interaction_state;
        if !presets::remove(&mut state.custom_filter_presets, idx) {
            return Task::none();
        }
        let last = state.custom_filter_presets.len().saturating_sub(1);
        state.active_custom_filter_tab = state.active_custom_filter_tab.min(last);
        state.editing_custom_filter =
            presets::edited_after_removal(state.editing_custom_filter, idx);
        // A rename in SCH Filter follows its preset when Properties removes
        // another one, and ends with its own (#2632).
        state.filter_preset_rename = (state.filter_preset_rename.take()).and_then(|(at, text)| {
            presets::edited_after_removal(Some(at), idx).map(|at| (at, text))
        });
        self.sync_and_persist_custom_filter_presets()
    }

    pub(crate) fn handle_select_custom_filter_tab(&mut self, idx: usize) -> Task<Message> {
        handle_select_custom_filter_tab(self, idx)
    }

    pub(crate) fn handle_rename_custom_filter_preset(
        &mut self,
        idx: usize,
        name: String,
    ) -> Task<Message> {
        handle_rename_custom_filter_preset(self, idx, name)
    }

    /// Document Options' member chip. On the preset selected for editing
    /// the filter follows, so the filter and that preset stay one set.
    pub(crate) fn handle_toggle_custom_filter_preset_member(
        &mut self,
        idx: usize,
        filter: SelectionFilter,
    ) -> Task<Message> {
        handle_toggle_custom_filter_preset_member(self, idx, filter)
    }

    pub(crate) fn handle_capture_custom_filter_preset(&mut self, idx: usize) -> Task<Message> {
        handle_capture_custom_filter_preset(self, idx)
    }

    /// The preset selected for editing takes the kinds that are on, and is
    /// saved; nothing while none is selected (#2873).
    fn save_edited_custom_filter_preset(&mut self) -> Task<Message> {
        save_edited_custom_filter_preset(self)
    }

    /// Mirror the edited preset into the panel context now: the Active Bar
    /// dispatch runs no `finish_update`, so its mirror sync would leave the
    /// panels a step behind (#2873).
    fn mirror_edited_custom_filter(&mut self) {
        mirror_edited_custom_filter(self)
    }

    /// Mirror the in-memory preset list + active-tab index into the
    /// panel context (so the Properties panel re-renders) and persist
    /// to disk.
    fn sync_and_persist_custom_filter_presets(&mut self) -> Task<Message> {
        sync_and_persist_custom_filter_presets(self)
    }
}

fn handle_active_bar_filter_toggle(app: &mut Signex, filter: SelectionFilter) -> Task<Message> {
    if app.interaction_state.selection_filters.contains(&filter) {
        app.interaction_state.selection_filters.remove(&filter);
    } else {
        app.interaction_state.selection_filters.insert(filter);
    }
    app.document_view.panel_ctx.selection_filters = app.interaction_state.selection_filters.clone();
    app.save_edited_custom_filter_preset()
}

fn handle_active_bar_all_filters_toggle(app: &mut Signex) -> Task<Message> {
    let all_on = app.interaction_state.selection_filters.len() == SelectionFilter::ALL.len();
    app.set_all_selection_filters(!all_on)
}

fn set_all_selection_filters(app: &mut Signex, all: bool) -> Task<Message> {
    if all {
        app.set_selection_filters(SelectionFilter::ALL.iter().copied().collect())
    } else {
        app.set_selection_filters(std::collections::HashSet::new())
    }
}

fn set_selection_filters(
    app: &mut Signex,
    filters: std::collections::HashSet<SelectionFilter>,
) -> Task<Message> {
    app.interaction_state.selection_filters = filters;
    app.document_view.panel_ctx.selection_filters = app.interaction_state.selection_filters.clone();
    app.interaction_state.editing_custom_filter = None;
    app.mirror_edited_custom_filter();
    Task::none()
}

fn handle_sch_filter(app: &mut Signex, msg: SchFilterMsg) -> Task<Message> {
    match msg {
        SchFilterMsg::KindToggled(filter) => app.handle_active_bar_filter_toggle(filter),
        SchFilterMsg::AllPicked => app.set_all_selection_filters(true),
        SchFilterMsg::NonePicked => app.set_all_selection_filters(false),
        SchFilterMsg::PresetApplied(idx) => app.handle_click_custom_filter_preset(idx),
        SchFilterMsg::PresetSaved => app.handle_save_current_filter_preset(),
        SchFilterMsg::PresetRenameStarted(idx) => {
            let name = app
                .interaction_state
                .custom_filter_presets
                .get(idx)
                .map(|preset| preset.name.clone());
            app.interaction_state.filter_preset_rename = name.map(|n| (idx, n));
            Task::none()
        }
        SchFilterMsg::PresetRenameTyped(typed) => {
            if let Some((_, name)) = &mut app.interaction_state.filter_preset_rename {
                *name = typed;
            }
            Task::none()
        }
        SchFilterMsg::PresetRenamed(idx, name) => {
            app.interaction_state.filter_preset_rename = None;
            app.handle_rename_custom_filter_preset(idx, name)
        }
        SchFilterMsg::PresetDeleted(idx) => {
            app.interaction_state.filter_preset_rename = None;
            app.handle_remove_custom_filter_preset(idx)
        }
    }
}

fn handle_save_current_filter_preset(app: &mut Signex) -> Task<Message> {
    let state = &mut app.interaction_state;
    let active = &state.selection_filters;
    let Some(idx) = presets::add(&mut state.custom_filter_presets, |f| active.contains(&f)) else {
        return Task::none();
    };
    state.active_custom_filter_tab = idx;
    state.editing_custom_filter = Some(idx);
    app.sync_and_persist_custom_filter_presets()
}

fn handle_click_custom_filter_preset(app: &mut Signex, idx: usize) -> Task<Message> {
    let state = &mut app.interaction_state;
    let len = state.custom_filter_presets.len();
    let clicked = presets::click(&mut state.editing_custom_filter, idx, len);
    app.mirror_edited_custom_filter();
    if clicked != Some(PresetClick::Selected) {
        return Task::none();
    }
    let state = &mut app.interaction_state;
    state.selection_filters = state.custom_filter_presets[idx].as_set();
    state.active_custom_filter_tab = idx;
    app.document_view.panel_ctx.selection_filters = state.selection_filters.clone();
    app.document_view.panel_ctx.active_custom_filter_tab = idx;
    Task::none()
}

fn handle_add_custom_filter_preset(app: &mut Signex) -> Task<Message> {
    let state = &mut app.interaction_state;
    let Some(idx) = presets::add(&mut state.custom_filter_presets, |_| true) else {
        return Task::none();
    };
    state.active_custom_filter_tab = idx;
    app.sync_and_persist_custom_filter_presets()
}

fn handle_select_custom_filter_tab(app: &mut Signex, idx: usize) -> Task<Message> {
    let len = app.interaction_state.custom_filter_presets.len();
    if idx >= len {
        return Task::none();
    }
    app.interaction_state.active_custom_filter_tab = idx;
    app.document_view.panel_ctx.active_custom_filter_tab = idx;
    Task::none()
}

fn handle_rename_custom_filter_preset(app: &mut Signex, idx: usize, name: String) -> Task<Message> {
    if !presets::rename(&mut app.interaction_state.custom_filter_presets, idx, name) {
        return Task::none();
    }
    app.sync_and_persist_custom_filter_presets()
}

fn handle_toggle_custom_filter_preset_member(
    app: &mut Signex,
    idx: usize,
    filter: SelectionFilter,
) -> Task<Message> {
    let state = &mut app.interaction_state;
    if !presets::toggle_member(&mut state.custom_filter_presets, idx, filter) {
        return Task::none();
    }
    if state.editing_custom_filter == Some(idx) {
        state.selection_filters = state.custom_filter_presets[idx].as_set();
        app.document_view.panel_ctx.selection_filters = state.selection_filters.clone();
    }
    app.sync_and_persist_custom_filter_presets()
}

fn handle_capture_custom_filter_preset(app: &mut Signex, idx: usize) -> Task<Message> {
    let state = &mut app.interaction_state;
    let active = &state.selection_filters;
    if !presets::capture(&mut state.custom_filter_presets, idx, |f| {
        active.contains(&f)
    }) {
        return Task::none();
    }
    app.sync_and_persist_custom_filter_presets()
}

fn save_edited_custom_filter_preset(app: &mut Signex) -> Task<Message> {
    match app.interaction_state.editing_custom_filter {
        Some(idx) => app.handle_capture_custom_filter_preset(idx),
        None => Task::none(),
    }
}

fn mirror_edited_custom_filter(app: &mut Signex) {
    app.document_view.panel_ctx.selection_filter.editing = app.edited_custom_filter();
}

fn sync_and_persist_custom_filter_presets(app: &mut Signex) -> Task<Message> {
    let presets = app.interaction_state.custom_filter_presets.clone();
    app.document_view.panel_ctx.custom_filter_presets = presets.clone();
    app.document_view.panel_ctx.active_custom_filter_tab =
        app.interaction_state.active_custom_filter_tab;
    app.mirror_edited_custom_filter();
    crate::fonts::background_pref_write(crate::fonts::SCHEMATIC_FILTER_PRESETS, move || {
        crate::fonts::write_filter_presets(crate::fonts::SCHEMATIC_FILTER_PRESETS, &presets)
    })
}
