//! Measurement edits of a Component Preview row: a number field and its
//! unit menu (prefix and unit), stored as the canonical `{base, unit token}`.
//!
//! The unit comes from the class template's slot where one fixes it,
//! otherwise from the row (custom parameters pick theirs). A typed value
//! that breaks its slot (zero or a negative the slot does not allow) is
//! refused: it is not stored, the reason is kept in
//! `ComponentPreviewState::params_error` for the field to show, and Save
//! is blocked until it is fixed. A value that was already stored stays as
//! it is until it is edited.

use signex_library::{
    ParamKind, ParamSlot, ParamValue, commit_measurement as commit_typed, commit_slot_measurement,
    param_edit::{split_typed_prefix, typed_number_and_prefix},
    slot_field_seed, slot_unit,
};
use signex_types::quantity::{MantissaError, SiPrefix, Unit, parse_mantissa};

use crate::library::prefix_choice::effective_prefix;
use crate::library::state::{RowEditor, RowEditorMut};
use crate::library::unit_choice::unit_change_note;

/// The measurement slot with a known unit behind `name`'s pending edit.
pub(super) fn measurement_slot(state: RowEditor<'_>, name: &str) -> Option<ParamSlot> {
    state
        .gui
        .params_slot
        .get(name)
        .filter(|s| s.kind == ParamKind::Measurement && slot_unit(s).is_some())
        .cloned()
}

/// The unit an edit commits under: the slot's, else the row's own
/// `unit_token` when that is a known unit. `None` keeps the raw text editor.
pub(super) fn editing_unit(slot: Option<&ParamSlot>, unit_token: &str) -> Option<Unit> {
    slot.and_then(slot_unit)
        .or_else(|| Unit::from_alias(unit_token.trim()))
}

/// The known unit `name`'s field edits in: its slot's, else the stored
/// measurement's.
fn field_unit(state: RowEditor<'_>, name: &str) -> Option<Unit> {
    let stored = match state.draft.row.parameters.get(name) {
        Some(ParamValue::Measurement { unit, .. }) => unit.as_str(),
        _ => "",
    };
    editing_unit(measurement_slot(state, name).as_ref(), stored)
}

/// Live-update the edit buffer for a measurement parameter row. A `k`,
/// `M` or `u` (`µ`) typed at the end of the number stays in the field as
/// typed and picks that prefix on commit (mockup row 139); any other
/// prefix or unit typed into the number (`4k7`) is refused at once.
pub(super) fn set_measurement_buf(
    state: &mut RowEditorMut<'_>,
    name: String,
    buf: String,
    slot: Option<ParamSlot>,
) {
    if let Some(slot) = slot {
        state.gui.params_slot.insert(name.clone(), slot);
    }
    let pending_letter = field_unit(state.as_editor(), &name)
        .is_some_and(|unit| split_typed_prefix(&buf, &unit).is_some());
    match parse_mantissa(&buf) {
        Err(e @ (MantissaError::HasLetters(_) | MantissaError::Comma(_))) if !pending_letter => {
            state.gui.params_error.insert(name.clone(), e.to_string());
        }
        _ => {
            state.gui.params_error.remove(&name);
        }
    }
    state.gui.params_edit_buf.insert(name, buf);
    state.draft.note_edit();
}

/// Store the outcome of a typed commit, or keep the reason it was refused.
/// An outcome equal to the stored value changes nothing (not even `dirty`).
fn apply(state: &mut RowEditorMut<'_>, name: String, result: Result<ParamValue, String>) {
    state.gui.params_note.remove(&name);
    match result {
        Ok(value) => {
            if state.draft.row.parameters.get(&name) != Some(&value) {
                state.draft.row.parameters.insert(name.clone(), value);
                state.draft.mark_dirty();
            }
            // The field reads from the stored value again.
            state.gui.params_edit_buf.remove(&name);
            state.gui.params_prefix.remove(&name);
            state.gui.params_slot.remove(&name);
            state.gui.params_error.remove(&name);
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!("Parameter '{name}' refused: {why}"));
            state.gui.params_error.insert(name, why);
        }
    }
}

/// Commit a measurement parameter from its edit buffer.
///
/// With a known unit the buffer is a plain number in the picked SI prefix
/// (by default the prefix the stored value displays with), or a number
/// ending in a typed `k` / `M` / `u` that picks its own, stored
/// canonical (`{4700, "ohm"}` for 4.7 + k). A stored value the field
/// still shows as it was is left exactly as it is. A unit string that is
/// not a known unit keeps the raw number and its string.
pub(super) fn commit_measurement(state: &mut RowEditorMut<'_>, name: String, unit: String) {
    let Some(buf) = state.gui.params_edit_buf.get(&name).cloned() else {
        return;
    };
    let slot = measurement_slot(state.as_editor(), &name);
    let Some(known) = editing_unit(slot.as_ref(), &unit) else {
        if let Some(value) = crate::numeric_field::parse_field_f64(&buf) {
            state.gui.params_error.remove(&name);
            state
                .draft
                .row
                .parameters
                .insert(name, ParamValue::Measurement { value, unit });
            state.draft.mark_dirty();
        }
        return;
    };
    let picked = effective_prefix(&known, state.as_editor().measurement_prefix(&name));
    let (buf, prefix) = typed_number_and_prefix(&buf, picked, &known);
    let existing = state.draft.row.parameters.get(&name);
    let result = match &slot {
        Some(slot) => commit_slot_measurement(existing, &buf, prefix, slot),
        None => commit_typed(existing, &buf, prefix, &known).map_err(|e| e.to_string()),
    };
    apply(state, name, result);
}

/// The user picked an SI prefix for a measurement's number: remember it
/// and commit the buffered number (or the stored one) in that prefix.
pub(super) fn pick_prefix(
    state: &mut RowEditorMut<'_>,
    name: String,
    unit: String,
    prefix: SiPrefix,
    slot: Option<ParamSlot>,
) {
    state.gui.params_unit_menu = None;
    if let Some(slot) = slot {
        state.gui.params_slot.insert(name.clone(), slot);
    }
    let Some(known) = editing_unit(measurement_slot(state.as_editor(), &name).as_ref(), &unit)
    else {
        return;
    };
    // Seed the buffer with the number the field shows, so a pick with
    // nothing typed still commits it in the new prefix. A slot's field
    // shows `slot_field_seed` (a plain number or an unknown unit too);
    // a free parameter's shows the stored measurement's number.
    if !state.gui.params_edit_buf.contains_key(&name) {
        let seed = state.draft.row.parameters.get(&name).and_then(|v| {
            match measurement_slot(state.as_editor(), &name) {
                Some(_) => Some(slot_field_seed(v, &known).0),
                None => v.measurement_parts().map(|p| p.mantissa),
            }
        });
        if let Some(seed) = seed {
            state.gui.params_edit_buf.insert(name.clone(), seed);
            state.draft.note_edit();
        }
    }
    // A pick wins over a letter still pending at the end of the number.
    if let Some(buf) = state.gui.params_edit_buf.get_mut(&name)
        && let Some((number, _)) = split_typed_prefix(buf, &known)
    {
        *buf = number;
    }
    state
        .gui
        .params_prefix
        .insert(name.clone(), effective_prefix(&known, prefix));
    commit_measurement(state, name, unit);
}

/// The user picked a unit for a custom measurement row (a template slot
/// fixes its own). Like the Edit Component Details modal it keeps the
/// number as shown and its prefix, so 4.7 k stays 4.7 k in the new unit.
/// Picking the unit the row already has changes nothing.
pub(super) fn pick_unit(state: &mut RowEditorMut<'_>, name: String, unit: String) {
    state.gui.params_unit_menu = None;
    let Some(new_unit) = Unit::from_alias(unit.trim()) else {
        return;
    };
    let Some(stored) = state.draft.row.parameters.get(&name) else {
        return;
    };
    let ParamValue::Measurement { value, .. } = stored else {
        return;
    };
    let (mantissa, shown) = match (
        state.gui.params_edit_buf.get(&name),
        stored.measurement_parts(),
    ) {
        (Some(buf), _) => (buf.clone(), state.as_editor().measurement_prefix(&name)),
        (None, Some(parts)) => (parts.mantissa, parts.prefix),
        (None, None) => (value.to_string(), SiPrefix::One),
    };
    let prefix = effective_prefix(&new_unit, shown);
    let before = stored.as_quantity().map(|q| q.unit().clone());
    let result =
        commit_typed(Some(stored), &mantissa, prefix, &new_unit).map_err(|e| e.to_string());
    let ok = result.is_ok();
    apply(state, name.clone(), result);
    // The number is kept as shown, so a changed unit reinterprets it: say so.
    if ok
        && let Some(note) = state
            .draft
            .row
            .parameters
            .get(&name)
            .and_then(|v| unit_change_note(&name, before.as_ref(), v))
    {
        state.gui.params_note.insert(name, note);
    }
}
