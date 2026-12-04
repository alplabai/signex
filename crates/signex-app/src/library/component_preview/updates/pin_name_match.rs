//! Match by name on the pin map (#3507, mockup row 227): the matching is
//! `signex_library::match_pins_by_name`; this applies its exact pairs as
//! one edit and keeps its report, with the suggestions, for the view.

use crate::library::state::RowEditorMut;

use super::pin_map::set_override;

/// Run Match by name over the loaded symbol and footprint. Exact matches
/// become overrides (one undo step; none when nothing changes); the report
/// and the suggestions are kept for the view. Does nothing until both the
/// symbol and the footprint are loaded.
pub(super) fn match_by_name(state: &mut RowEditorMut<'_>, replace_overrides: bool) {
    let (Some(symbol), Some(footprint)) = (state.gui.symbol.as_ref(), state.gui.footprint.as_ref())
    else {
        return;
    };
    let pins: Vec<(&str, &str)> = symbol
        .pins
        .iter()
        .map(|p| (p.number.as_str(), p.name.as_str()))
        .collect();
    let pads: Vec<&str> = footprint.pads.iter().map(|p| p.number.as_str()).collect();
    let outcome = signex_library::match_pins_by_name(
        &pins,
        &pads,
        &state.draft.row.pin_map_overrides,
        replace_overrides,
    );
    if !outcome.changes_nothing() {
        for pair in &outcome.exact {
            set_override(
                &mut state.draft.row.pin_map_overrides,
                &pair.symbol_pin_number,
                &pair.footprint_pad_number,
            );
        }
        state.draft.mark_dirty();
    }
    let inline = &mut state.gui.pin_map_state;
    inline.expanded_row = None;
    inline.override_buf.clear();
    inline.name_match = Some(outcome);
}

/// Accept the suggestion for `pin`: the pin takes the suggested pad.
pub(super) fn accept(state: &mut RowEditorMut<'_>, pin: &str) {
    let Some(run) = state.gui.pin_map_state.name_match.as_mut() else {
        return;
    };
    let Some(at) = run.suggestions.iter().position(|s| s.pin == pin) else {
        return;
    };
    let suggestion = run.suggestions.remove(at);
    set_override(
        &mut state.draft.row.pin_map_overrides,
        &suggestion.pin,
        &suggestion.pad,
    );
    state.draft.mark_dirty();
}

/// Accept every suggestion of the last run.
pub(super) fn accept_all(state: &mut RowEditorMut<'_>) {
    let Some(run) = state.gui.pin_map_state.name_match.as_mut() else {
        return;
    };
    if run.suggestions.is_empty() {
        return;
    }
    for suggestion in std::mem::take(&mut run.suggestions) {
        set_override(
            &mut state.draft.row.pin_map_overrides,
            &suggestion.pin,
            &suggestion.pad,
        );
    }
    state.draft.mark_dirty();
}
