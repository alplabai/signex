//! Pin-map override edits for a Component Preview row.
//!
//! The pin map defaults to a 1:1 symbol-pin → footprint-pad mapping by
//! number; this module owns the inline override editor that lets a user
//! pin specific pads, plus the toolbar action that clears the overrides.
//! Match by name lives in `pin_name_match`.

use crate::library::state::RowEditorMut;

/// Clear every override, reverting to the default number-based match,
/// and collapse the inline override editor. The last Match by name
/// report goes with the overrides it described.
pub(super) fn clear_overrides(state: &mut RowEditorMut<'_>) {
    state.draft.row.pin_map_overrides.clear();
    state.gui.pin_map_state.expanded_row = None;
    state.gui.pin_map_state.override_buf.clear();
    state.gui.pin_map_state.name_match = None;
    state.draft.mark_dirty();
}

/// Point `pin` at `pad`: the existing override is updated in place, else a
/// new one is pushed.
pub(super) fn set_override(
    overrides: &mut Vec<signex_library::PinPadOverride>,
    pin: &str,
    pad: &str,
) {
    if let Some(existing) = overrides.iter_mut().find(|o| o.symbol_pin_number == pin) {
        existing.footprint_pad_number = pad.to_string();
    } else {
        overrides.push(signex_library::PinPadOverride::new(pin, pad));
    }
}

/// A pin set by hand no longer needs its suggestion from Match by name.
fn drop_suggestion(state: &mut RowEditorMut<'_>, pin: &str) {
    if let Some(run) = state.gui.pin_map_state.name_match.as_mut() {
        run.suggestions.retain(|s| s.pin != pin);
    }
}

/// Expand the inline override editor for `pin`, seeding the edit buffer
/// with that pin's current pad number (empty when unset).
pub(super) fn open_override_edit(state: &mut RowEditorMut<'_>, pin: String) {
    let seed = state
        .draft
        .row
        .pin_map_overrides
        .iter()
        .find(|o| o.symbol_pin_number == pin)
        .map(|o| o.footprint_pad_number.clone())
        .unwrap_or_default();
    state.gui.pin_map_state.expanded_row = Some(pin);
    state.gui.pin_map_state.override_buf = seed;
}

/// Live-update the override edit buffer, but only while `pin`'s row is
/// the one currently expanded. Half-typed text is an edit: a reload read
/// started before it lands stale (#1756).
pub(super) fn set_override_buf(state: &mut RowEditorMut<'_>, pin: String, value: String) {
    if state.gui.pin_map_state.expanded_row.as_deref() == Some(pin.as_str()) {
        state.gui.pin_map_state.override_buf = value;
        state.draft.note_edit();
    }
}

/// Commit an override for `pin`: an empty pad clears it, otherwise the
/// existing entry is updated in place or a new one is pushed. Collapses
/// the inline editor afterwards.
pub(super) fn add_override(state: &mut RowEditorMut<'_>, pin: String, pad: String) {
    let trimmed = pad.trim();
    if trimmed.is_empty() {
        state
            .draft
            .row
            .pin_map_overrides
            .retain(|o| o.symbol_pin_number != pin);
    } else {
        set_override(&mut state.draft.row.pin_map_overrides, &pin, trimmed);
        drop_suggestion(state, &pin);
    }
    state.gui.pin_map_state.expanded_row = None;
    state.gui.pin_map_state.override_buf.clear();
    state.draft.mark_dirty();
}

/// Discard the edit buffer and collapse the inline override editor
/// without touching the stored overrides.
pub(super) fn cancel_override_edit(state: &mut RowEditorMut<'_>) {
    state.gui.pin_map_state.expanded_row = None;
    state.gui.pin_map_state.override_buf.clear();
}

/// Remove `pin`'s override entry and collapse the inline editor.
pub(super) fn remove_override(state: &mut RowEditorMut<'_>, pin: String) {
    state
        .draft
        .row
        .pin_map_overrides
        .retain(|o| o.symbol_pin_number != pin);
    state.gui.pin_map_state.expanded_row = None;
    state.gui.pin_map_state.override_buf.clear();
    state.draft.mark_dirty();
}
