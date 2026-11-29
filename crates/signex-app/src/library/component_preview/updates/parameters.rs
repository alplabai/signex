//! Parameter edits for a Component Preview row.
//!
//! Text and boolean parameters commit immediately; numeric and
//! measurement parameters are edited through a per-row buffer
//! (`params_edit_buf`) and committed on demand so a half-typed value is
//! never parsed.

use signex_library::ParamValue;

use super::measurement::{commit_measurement, editing_unit, measurement_slot};
use crate::library::messages::ParamKindMsg;
use crate::library::state::RowEditorMut;

/// Set a text parameter's value directly. Ignores an empty name.
pub(super) fn set_text(state: &mut RowEditorMut<'_>, name: String, value: String) {
    if !name.is_empty() {
        state
            .draft
            .row
            .parameters
            .insert(name, signex_library::ParamValue::Text(value));
        state.draft.mark_dirty();
    }
}

/// Live-update the edit buffer for a numeric parameter row.
pub(super) fn set_number_buf(state: &mut RowEditorMut<'_>, name: String, buf: String) {
    state.gui.params_edit_buf.insert(name, buf);
    state.draft.note_edit();
}

/// Commit a numeric parameter from its edit buffer, ignoring a buffer
/// that does not parse as `f64`.
pub(super) fn commit_number(state: &mut RowEditorMut<'_>, name: String) {
    if let Some(buf) = state.gui.params_edit_buf.get(&name).cloned()
        && let Some(value) = crate::numeric_field::parse_field_f64(&buf)
    {
        state
            .draft
            .row
            .parameters
            .insert(name, signex_library::ParamValue::Number(value));
        state.draft.mark_dirty();
    }
}

/// Toggle a boolean parameter.
pub(super) fn set_bool(state: &mut RowEditorMut<'_>, name: String, value: bool) {
    state
        .draft
        .row
        .parameters
        .insert(name, signex_library::ParamValue::Bool(value));
    state.draft.mark_dirty();
}

/// Drop a parameter from the row.
pub(super) fn remove(state: &mut RowEditorMut<'_>, name: String) {
    state.draft.row.parameters.remove(&name);
    state.gui.params_edit_buf.remove(&name);
    state.gui.params_prefix.remove(&name);
    state.gui.params_slot.remove(&name);
    state.gui.params_error.remove(&name);
    state.gui.params_note.remove(&name);
    state.draft.mark_dirty();
}

/// Commit every parseable numeric / measurement edit buffer into the row
/// so a save does not drop a typed value. A buffer that does not parse,
/// or a measurement the editor refuses (a prefix typed into the number,
/// a value that overflows, zero or a negative the class template does not
/// allow), stays put and the first such parameter is named in the `Err`
/// with the reason, so the caller refuses the save instead of silently
/// dropping the typed text. A buffer whose parameter is no longer a
/// number / measurement is dead and is discarded.
pub(crate) fn flush_edit_buffers(state: &mut RowEditorMut<'_>) -> Result<(), String> {
    let scope = state.draft.begin_edit();
    let result = flush_buffers(state);
    state.draft.finish_edit(scope);
    result
}

fn flush_buffers(state: &mut RowEditorMut<'_>) -> Result<(), String> {
    let mut refused: Option<String> = None;
    let names: Vec<String> = state.gui.params_edit_buf.keys().cloned().collect();
    for name in names {
        let slot = measurement_slot(state.as_editor(), &name);
        // A class-template measurement slot decides how its buffer is
        // committed, whatever kind the stored value has (a legacy plain
        // number in a slot is edited as a measurement, like on Enter).
        let unit = match (&slot, state.draft.row.parameters.get(&name)) {
            (Some(slot), _) => Some(slot.unit.clone().unwrap_or_default()),
            (None, Some(ParamValue::Number(_))) => None,
            (None, Some(ParamValue::Measurement { unit, .. })) => Some(unit.clone()),
            _ => {
                state.gui.params_edit_buf.remove(&name);
                continue;
            }
        };
        let typed = unit
            .as_deref()
            .is_some_and(|u| editing_unit(slot.as_ref(), u).is_some());
        match unit {
            None => commit_number(state, name.clone()),
            Some(unit) => commit_measurement(state, name.clone(), unit),
        }
        let Some(buf) = state.gui.params_edit_buf.get(&name) else {
            continue;
        };
        // A raw number commit leaves its buffer; a typed one that is still
        // here was refused.
        if !typed && crate::numeric_field::parse_field_f64(buf).is_some() {
            state.gui.params_edit_buf.remove(&name);
            state.gui.params_prefix.remove(&name);
        } else if refused.is_none() {
            let why = state
                .gui
                .params_error
                .get(&name)
                .cloned()
                .unwrap_or_else(|| "is not a valid number".to_string());
            refused = Some(format!("parameter '{name}': {why}"));
        }
    }
    match refused {
        Some(msg) => Err(msg),
        None => Ok(()),
    }
}

/// Add a custom parameter row with an empty value of the chosen kind,
/// named by `new_param_name`. Ignores a blank name and a name that
/// already exists, so an existing value is never overwritten.
pub(super) fn add_custom(state: &mut RowEditorMut<'_>, kind: ParamKindMsg) {
    let name = state.gui.new_param_name.clone();
    let trimmed = name.trim();
    if trimmed.is_empty() || state.draft.row.parameters.contains_key(trimmed) {
        return;
    }
    let value = match kind {
        ParamKindMsg::Text => signex_library::ParamValue::Text(String::new()),
        ParamKindMsg::Number => signex_library::ParamValue::Number(0.0),
        ParamKindMsg::Bool => signex_library::ParamValue::Bool(false),
        ParamKindMsg::Measurement(unit) => {
            signex_library::ParamValue::Measurement { value: 0.0, unit }
        }
    };
    state
        .draft
        .row
        .parameters
        .insert(trimmed.to_string(), value);
    state.gui.new_param_name.clear();
    state.draft.mark_dirty();
}

#[cfg(test)]
mod tests {
    use super::super::measurement::{pick_prefix, pick_unit, set_measurement_buf};
    use super::*;
    use crate::library::state::ComponentPreviewState;
    use signex_library::{
        ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
        ParamMap, PlmReserved, PrimitiveRef,
    };
    use signex_types::quantity::SiPrefix;

    use uuid::Uuid;

    const NON_FINITE: [&str; 5] = ["nan", "inf", "-inf", "1e999", "-1e999"];

    fn fixture() -> ComponentPreviewState {
        let row = ComponentRow {
            alternate_symbols: Vec::new(),
            row_id: Uuid::now_v7(),
            internal_pn: InternalPn::new("TEST_PN"),
            class: ComponentClass::generic(),
            datasheet: DatasheetRef::default(),
            datasheet_label: String::new(),
            description: String::new(),
            more_datasheets: Vec::new(),
            state: LifecycleState::Draft,
            symbol_ref: PrimitiveRef::new(Uuid::now_v7(), Uuid::now_v7()),
            footprint_ref: None,
            alternate_footprints: Vec::new(),
            sim_ref: None,
            pin_map_overrides: Vec::new(),
            primary_mpn: ManufacturerPart::draft("Acme", "ACM-001"),
            alternates: Vec::new(),
            supply: Vec::new(),
            parameters: ParamMap::new(),
            plm: PlmReserved::default(),
            version: "0.0.1".into(),
            released: false,
            symbol_version: String::new(),
            footprint_version: String::new(),
            sim_version: String::new(),
            created: chrono::Utc::now(),
            updated: chrono::Utc::now(),
            content_hash: [0u8; 32],
            server_revision: None,
        };
        ComponentPreviewState::from_row(row)
    }

    /// #828 -- a number cell keeps its stored value when the buffer is
    /// `nan` / `inf` / an overflow, and a good buffer still commits.
    #[test]
    fn commit_number_refuses_non_finite() {
        for bad in NON_FINITE {
            let mut state = fixture();
            state
                .draft
                .row
                .parameters
                .insert("tcr".into(), ParamValue::Number(5.0));
            set_number_buf(&mut state.editor_mut(), "tcr".into(), bad.into());
            commit_number(&mut state.editor_mut(), "tcr".into());
            assert_eq!(
                state.draft.row.parameters.get("tcr"),
                Some(&ParamValue::Number(5.0)),
                "{bad:?}"
            );
            assert!(!state.draft.dirty, "{bad:?} must not dirty the row");
        }
        let mut state = fixture();
        set_number_buf(&mut state.editor_mut(), "tcr".into(), "7.5".into());
        commit_number(&mut state.editor_mut(), "tcr".into());
        assert_eq!(
            state.draft.row.parameters.get("tcr"),
            Some(&ParamValue::Number(7.5))
        );
    }

    /// A buffer that is mid-edit (`12.5e`) is not a number yet: nothing
    /// commits and the typed text stays in the buffer for the user to fix.
    #[test]
    fn commit_number_skips_a_mid_edit_buffer() {
        let mut state = fixture();
        set_number_buf(&mut state.editor_mut(), "tcr".into(), "12.5e".into());
        commit_number(&mut state.editor_mut(), "tcr".into());
        assert!(!state.draft.row.parameters.contains_key("tcr"));
        assert!(!state.draft.dirty);
        assert_eq!(
            state.gui.params_edit_buf.get("tcr").map(String::as_str),
            Some("12.5e")
        );
    }

    /// #828 -- same contract for a measurement cell; the unit is untouched.
    #[test]
    fn commit_measurement_refuses_non_finite() {
        let stored = ParamValue::Measurement {
            value: 12.0,
            unit: "V".into(),
        };
        for bad in NON_FINITE {
            let mut state = fixture();
            state
                .draft
                .row
                .parameters
                .insert("vmax".into(), stored.clone());
            set_measurement_buf(&mut state.editor_mut(), "vmax".into(), bad.into(), None);
            commit_measurement(&mut state.editor_mut(), "vmax".into(), "V".into());
            assert_eq!(
                state.draft.row.parameters.get("vmax"),
                Some(&stored),
                "{bad:?}"
            );
            assert!(!state.draft.dirty, "{bad:?} must not dirty the row");
        }
        let mut state = fixture();
        set_measurement_buf(&mut state.editor_mut(), "vmax".into(), "12.5".into(), None);
        commit_measurement(&mut state.editor_mut(), "vmax".into(), "V".into());
        assert_eq!(
            state.draft.row.parameters.get("vmax"),
            Some(&ParamValue::Measurement {
                value: 12.5,
                unit: "V".into(),
            })
        );
    }

    /// #1356 -- Save flushes a typed number / measurement still in its
    /// edit buffer into the row, and empties the buffer.
    #[test]
    fn flush_commits_buffered_values_before_save() {
        let mut state = fixture();
        state
            .draft
            .row
            .parameters
            .insert("tcr".into(), ParamValue::Number(1.0));
        state.draft.row.parameters.insert(
            "vmax".into(),
            ParamValue::Measurement {
                value: 1.0,
                unit: "V".into(),
            },
        );
        set_number_buf(&mut state.editor_mut(), "tcr".into(), "7.5".into());
        set_measurement_buf(&mut state.editor_mut(), "vmax".into(), "12".into(), None);
        assert_eq!(flush_edit_buffers(&mut state.editor_mut()), Ok(()));
        assert_eq!(
            state.draft.row.parameters.get("tcr"),
            Some(&ParamValue::Number(7.5))
        );
        assert_eq!(
            state.draft.row.parameters.get("vmax"),
            Some(&ParamValue::Measurement {
                value: 12.0,
                unit: "V".into()
            })
        );
        assert!(state.gui.params_edit_buf.is_empty());
    }

    /// #1356 -- removing a parameter drops its buffer too, so the dead
    /// text cannot keep the tab dirty or resurface.
    #[test]
    fn remove_clears_the_edit_buffer() {
        let mut state = fixture();
        state
            .draft
            .row
            .parameters
            .insert("tcr".into(), ParamValue::Number(1.0));
        set_number_buf(&mut state.editor_mut(), "tcr".into(), "7".into());
        remove(&mut state.editor_mut(), "tcr".into());
        assert!(state.gui.params_edit_buf.is_empty());
    }

    /// #1356 -- the kind pill adds the parameter named in the input.
    #[test]
    fn add_custom_uses_the_typed_name() {
        let mut state = fixture();
        add_custom(&mut state.editor_mut(), ParamKindMsg::Number);
        assert!(
            state.draft.row.parameters.is_empty(),
            "blank name adds nothing"
        );
        state.gui.new_param_name = "  gain ".into();
        add_custom(&mut state.editor_mut(), ParamKindMsg::Number);
        assert_eq!(
            state.draft.row.parameters.get("gain"),
            Some(&ParamValue::Number(0.0))
        );
        assert!(state.gui.new_param_name.is_empty());
    }

    /// An existing parameter is never replaced by adding the same name.
    #[test]
    fn add_custom_keeps_an_existing_value() {
        let mut state = fixture();
        let stored = ParamValue::Measurement {
            value: 10000.0,
            unit: "ohm".into(),
        };
        state
            .draft
            .row
            .parameters
            .insert("resistance".into(), stored.clone());
        state.gui.new_param_name = "resistance".into();
        add_custom(&mut state.editor_mut(), ParamKindMsg::Text);
        assert_eq!(state.draft.row.parameters.get("resistance"), Some(&stored));
        assert!(!state.draft.dirty);
        assert_eq!(state.gui.new_param_name, "resistance");
    }

    /// A save is refused for an unparseable buffer (named in the error);
    /// a buffer for a now-Text parameter is discarded.
    #[test]
    fn flush_reports_unparseable_and_drops_dead_buffers() {
        let mut state = fixture();
        state
            .draft
            .row
            .parameters
            .insert("tcr".into(), ParamValue::Number(1.0));
        state
            .draft
            .row
            .parameters
            .insert("note".into(), ParamValue::Text("x".into()));
        set_number_buf(&mut state.editor_mut(), "tcr".into(), "12x".into());
        set_number_buf(&mut state.editor_mut(), "note".into(), "5".into());
        let err = flush_edit_buffers(&mut state.editor_mut()).unwrap_err();
        assert!(err.contains("tcr"), "{err}");
        assert_eq!(
            state.draft.row.parameters.get("tcr"),
            Some(&ParamValue::Number(1.0))
        );
        assert!(state.gui.params_edit_buf.contains_key("tcr"));
        assert!(!state.gui.params_edit_buf.contains_key("note"));
    }

    fn meas(value: f64, unit: &str) -> ParamValue {
        ParamValue::Measurement {
            value,
            unit: unit.into(),
        }
    }

    fn state_with(name: &str, stored: ParamValue) -> ComponentPreviewState {
        let mut state = fixture();
        state.draft.row.parameters.insert(name.into(), stored);
        state
    }

    /// The prefix the picker shows next to a stored value, and the number
    /// the field seeds with, for the unit's editor.
    fn shown(state: &ComponentPreviewState, name: &str) -> (String, SiPrefix) {
        let parts = state.draft.row.parameters[name]
            .measurement_parts()
            .unwrap();
        (parts.mantissa, state.editor().measurement_prefix(name))
    }

    /// #1606: a legacy `{4.7, "kΩ"}` edits as 4.7 with the k picker, not
    /// as 4.7 ohm. Retyping the seed is a no-op; a real edit stores the
    /// base value.
    #[test]
    fn a_legacy_kilo_ohm_edits_as_4_7_with_the_k_picker() {
        let mut state = state_with("value", meas(4.7, "kΩ"));
        assert_eq!(shown(&state, "value"), ("4.7".into(), SiPrefix::Kilo));

        set_measurement_buf(&mut state.editor_mut(), "value".into(), "4.7".into(), None);
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(4.7, "kΩ"));
        assert!(
            !state.draft.dirty,
            "an unchanged commit must not dirty the row"
        );

        set_measurement_buf(&mut state.editor_mut(), "value".into(), "10".into(), None);
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(10_000.0, "ohm"));
        assert!(state.draft.dirty);
    }

    #[test]
    fn a_canonical_value_edits_in_its_shown_prefix() {
        let mut state = state_with("value", meas(4700.0, "ohm"));
        assert_eq!(shown(&state, "value"), ("4.7".into(), SiPrefix::Kilo));
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "4.7".into(), None);
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(4700.0, "ohm"));
        assert!(!state.draft.dirty);
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "5.6".into(), None);
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(5600.0, "ohm"));
    }

    #[test]
    fn picking_a_prefix_commits_the_number_in_it() {
        let mut state = state_with("value", meas(4700.0, "ohm"));
        pick_prefix(
            &mut state.editor_mut(),
            "value".into(),
            "ohm".into(),
            SiPrefix::Mega,
            None,
        );
        assert_eq!(
            state.draft.row.parameters["value"],
            meas(4_700_000.0, "ohm")
        );
        // A typed number picks up the prefix chosen afterwards.
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "33".into(), None);
        pick_prefix(
            &mut state.editor_mut(),
            "value".into(),
            "ohm".into(),
            SiPrefix::Kilo,
            None,
        );
        assert_eq!(state.draft.row.parameters["value"], meas(33_000.0, "ohm"));
    }

    /// Mockup row 139: `10k` typed into the number field stays as typed,
    /// with no refusal, and Enter stores 10 kΩ.
    #[test]
    fn a_trailing_prefix_letter_typed_into_the_number_picks_the_prefix() {
        let mut state = state_with("value", meas(4.7, "ohm"));
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "10k".into(), None);
        assert_eq!(
            state.gui.params_edit_buf.get("value").map(String::as_str),
            Some("10k")
        );
        assert!(state.gui.params_error.is_empty());
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(10_000.0, "ohm"));
        assert!(state.draft.dirty);
    }

    /// The letter resolves on commit, not per keystroke: `4k7` typed key
    /// by key is refused, not stored as 47 kΩ; `4.7k` typed key by key
    /// stores 4.7 kΩ.
    #[test]
    fn a_prefix_letter_typed_key_by_key_resolves_on_commit() {
        let mut state = state_with("value", meas(1000.0, "ohm"));
        for typed in ["4", "4k", "4k7"] {
            set_measurement_buf(&mut state.editor_mut(), "value".into(), typed.into(), None);
        }
        assert!(state.gui.params_error.contains_key("value"));
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(1000.0, "ohm"));
        assert!(!state.draft.dirty);

        let mut state = state_with("value", meas(1000.0, "ohm"));
        for typed in ["4", "4.", "4.7", "4.7k"] {
            set_measurement_buf(&mut state.editor_mut(), "value".into(), typed.into(), None);
            assert!(state.gui.params_error.is_empty(), "{typed}");
        }
        commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["value"], meas(4700.0, "ohm"));
    }

    /// A prefix picked while a letter is pending wins over the letter.
    #[test]
    fn a_picked_prefix_wins_over_a_pending_letter() {
        let mut state = state_with("value", meas(1000.0, "ohm"));
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "2.2k".into(), None);
        pick_prefix(
            &mut state.editor_mut(),
            "value".into(),
            "ohm".into(),
            SiPrefix::Mega,
            None,
        );
        assert_eq!(state.draft.row.parameters["value"], meas(2.2e6, "ohm"));
    }

    /// A slot's unit decides which letters count: `100u` on a farad slot
    /// picks micro, a `k` on it is refused like any other letter.
    #[test]
    fn a_slot_unit_decides_which_typed_prefix_letters_count() {
        let mut state = fixture();
        let cap = slot("value", "F");
        set_measurement_buf(
            &mut state.editor_mut(),
            "value".into(),
            "100u".into(),
            Some(cap.clone()),
        );
        assert!(state.gui.params_error.is_empty());
        commit_measurement(&mut state.editor_mut(), "value".into(), "F".into());
        assert_eq!(state.draft.row.parameters["value"], meas(100e-6, "F"));

        set_measurement_buf(
            &mut state.editor_mut(),
            "value".into(),
            "4.7k".into(),
            Some(cap),
        );
        assert!(state.gui.params_error.contains_key("value"));
        assert_eq!(
            state.gui.params_edit_buf.get("value").map(String::as_str),
            Some("4.7k")
        );
    }

    #[test]
    fn a_prefix_typed_into_the_number_field_is_refused() {
        for typed in ["4k7", "4.7uF"] {
            let mut state = state_with("value", meas(4700.0, "ohm"));
            set_measurement_buf(&mut state.editor_mut(), "value".into(), typed.into(), None);
            commit_measurement(&mut state.editor_mut(), "value".into(), "ohm".into());
            assert_eq!(
                state.draft.row.parameters["value"],
                meas(4700.0, "ohm"),
                "{typed}"
            );
            assert!(!state.draft.dirty, "{typed}");
            assert_eq!(
                state.gui.params_edit_buf.get("value").map(String::as_str),
                Some(typed)
            );
        }
    }

    #[test]
    fn a_unit_without_prefixes_ignores_a_stale_pick() {
        let mut state = state_with("tolerance", meas(1.0, "%"));
        set_measurement_buf(
            &mut state.editor_mut(),
            "tolerance".into(),
            "5".into(),
            None,
        );
        pick_prefix(
            &mut state.editor_mut(),
            "tolerance".into(),
            "%".into(),
            SiPrefix::Kilo,
            None,
        );
        assert_eq!(state.draft.row.parameters["tolerance"], meas(5.0, "%"));
    }

    #[test]
    fn picking_a_unit_stores_that_unit_token() {
        let mut state = state_with("gain", meas(0.0, ""));
        pick_unit(&mut state.editor_mut(), "gain".into(), "F".into());
        assert_eq!(state.draft.row.parameters["gain"], meas(0.0, "F"));
        // A number typed before the pick is committed in the new unit.
        set_measurement_buf(&mut state.editor_mut(), "gain".into(), "100".into(), None);
        pick_prefix(
            &mut state.editor_mut(),
            "gain".into(),
            "F".into(),
            SiPrefix::Nano,
            None,
        );
        pick_unit(&mut state.editor_mut(), "gain".into(), "H".into());
        assert_eq!(state.draft.row.parameters["gain"], meas(1e-7, "H"));
    }

    #[test]
    fn an_unknown_unit_keeps_the_text_editor_and_its_string() {
        let mut state = state_with("len", meas(1.5, "furlong"));
        set_measurement_buf(&mut state.editor_mut(), "len".into(), "2".into(), None);
        commit_measurement(&mut state.editor_mut(), "len".into(), "furlong".into());
        assert_eq!(state.draft.row.parameters["len"], meas(2.0, "furlong"));
    }

    fn slot(name: &str, unit: &str) -> signex_library::ParamSlot {
        signex_library::ParamSlot {
            name: name.into(),
            kind: signex_library::ParamKind::Measurement,
            unit: Some(unit.into()),
            allow_zero: false,
            allow_negative: false,
            display_plus_minus: false,
        }
    }

    /// Type `text` into a slot's field and press Enter.
    fn enter(state: &mut ComponentPreviewState, name: &str, unit: &str, text: &str) {
        set_measurement_buf(
            &mut state.editor_mut(),
            name.into(),
            text.into(),
            Some(slot(name, unit)),
        );
        commit_measurement(&mut state.editor_mut(), name.into(), unit.into());
    }

    /// Zero on a capacitor slot is refused: nothing is stored, the field
    /// has the reason, and Save is blocked until it is fixed.
    #[test]
    fn a_zero_capacitance_is_refused_and_blocks_save() {
        let mut state = fixture();
        enter(&mut state, "value", "F", "0");
        assert!(!state.draft.row.parameters.contains_key("value"));
        assert!(!state.draft.dirty);
        let why = state
            .gui
            .params_error
            .get("value")
            .expect("the reason is shown");
        assert!(why.contains("zero not allowed"), "{why}");
        let err = flush_edit_buffers(&mut state.editor_mut()).unwrap_err();
        assert!(
            err.contains("value") && err.contains("zero not allowed"),
            "{err}"
        );
        // Fixing it clears the reason and Save goes through.
        enter(&mut state, "value", "F", "100");
        assert!(state.gui.params_error.is_empty());
        assert_eq!(flush_edit_buffers(&mut state.editor_mut()), Ok(()));
    }

    #[test]
    fn a_negative_resistance_is_refused_and_blocks_save() {
        let mut state = state_with("value", meas(4700.0, "ohm"));
        enter(&mut state, "value", "ohm", "-4.7");
        assert_eq!(state.draft.row.parameters["value"], meas(4700.0, "ohm"));
        assert!(!state.draft.dirty);
        let why = state
            .gui
            .params_error
            .get("value")
            .expect("the reason is shown");
        assert!(why.contains("negative not allowed"), "{why}");
        assert!(flush_edit_buffers(&mut state.editor_mut()).is_err());
    }

    /// A slot that allows a negative (an offset) takes it.
    #[test]
    fn a_slot_that_allows_a_negative_takes_it() {
        let mut state = fixture();
        let mut offset = slot("offset", "V");
        offset.allow_negative = true;
        set_measurement_buf(
            &mut state.editor_mut(),
            "offset".into(),
            "-5".into(),
            Some(offset),
        );
        commit_measurement(&mut state.editor_mut(), "offset".into(), "V".into());
        assert_eq!(state.draft.row.parameters["offset"], meas(-5.0, "V"));
    }

    /// Enter on a legacy wrong-unit value, number unchanged, rewrites
    /// nothing: the unit stays V, no refusal, not dirty. Editing it stores
    /// the number in the slot's unit.
    #[test]
    fn enter_on_a_legacy_wrong_unit_value_does_not_rewrite_it() {
        let mut state = state_with("value", meas(4.7, "V"));
        enter(&mut state, "value", "ohm", "4.7");
        assert_eq!(state.draft.row.parameters["value"], meas(4.7, "V"));
        assert!(!state.draft.dirty);
        assert!(state.gui.params_error.is_empty());

        enter(&mut state, "value", "ohm", "5.6");
        assert_eq!(state.draft.row.parameters["value"], meas(5.6, "ohm"));
        assert!(state.draft.dirty);
    }

    /// `1e308` with the M prefix overflows: refused with a message and
    /// Save is blocked, not silently dropped.
    #[test]
    fn an_overflowing_edit_is_refused_and_blocks_save() {
        let mut state = state_with("value", meas(4700.0, "ohm"));
        set_measurement_buf(
            &mut state.editor_mut(),
            "value".into(),
            "1e308".into(),
            Some(slot("value", "ohm")),
        );
        pick_prefix(
            &mut state.editor_mut(),
            "value".into(),
            "ohm".into(),
            SiPrefix::Mega,
            Some(slot("value", "ohm")),
        );
        assert_eq!(state.draft.row.parameters["value"], meas(4700.0, "ohm"));
        assert!(state.gui.params_error.contains_key("value"));
        let err = flush_edit_buffers(&mut state.editor_mut()).unwrap_err();
        assert!(err.contains("value"), "{err}");
        assert_eq!(state.draft.row.parameters["value"], meas(4700.0, "ohm"));
    }

    /// `4k7` shows its refusal as it is typed, before Enter or Save.
    #[test]
    fn a_prefix_typed_into_the_number_shows_the_refusal_at_once() {
        let mut state = state_with("value", meas(4700.0, "ohm"));
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "4k7".into(), None);
        assert!(state.gui.params_error.contains_key("value"));
        set_measurement_buf(&mut state.editor_mut(), "value".into(), "4.7".into(), None);
        assert!(state.gui.params_error.is_empty());
    }

    /// Picking the unit a row already has changes nothing, not even dirty.
    #[test]
    fn re_picking_the_same_unit_is_not_an_edit() {
        let mut state = state_with("gain", meas(4700.0, "ohm"));
        pick_unit(&mut state.editor_mut(), "gain".into(), "ohm".into());
        assert_eq!(state.draft.row.parameters["gain"], meas(4700.0, "ohm"));
        assert!(!state.draft.dirty);
    }

    /// The component editor keeps the number and prefix on a unit pick,
    /// like the Edit Component Details modal: 4.7 k stays 4.7 k where the
    /// new unit has the prefix, and the number alone stays where it has not.
    #[test]
    fn a_unit_pick_keeps_the_number_and_prefix() {
        let mut state = state_with("gain", meas(4.7, "kΩ"));
        pick_unit(&mut state.editor_mut(), "gain".into(), "V".into());
        assert_eq!(state.draft.row.parameters["gain"], meas(4700.0, "V"));
        assert!(state.draft.dirty);

        // Farad has no kilo: the shown 4.7 stays 4.7 F, not 4700 F.
        let mut state = state_with("gain", meas(4.7, "kΩ"));
        pick_unit(&mut state.editor_mut(), "gain".into(), "F".into());
        assert_eq!(state.draft.row.parameters["gain"], meas(4.7, "F"));
    }

    /// Save on a slot row stored as a plain number commits it as a
    /// measurement, like Enter: `10` with k stores 10000 ohm, and the slot's
    /// rules apply (a negative resistance, a zero capacitance are refused).
    #[test]
    fn save_commits_a_plain_number_in_a_slot_like_enter() {
        let res = slot("value", "ohm");
        let mut state = state_with("value", ParamValue::Number(4.7));
        set_measurement_buf(
            &mut state.editor_mut(),
            "value".into(),
            "10".into(),
            Some(res.clone()),
        );
        state
            .gui
            .params_prefix
            .insert("value".into(), SiPrefix::Kilo);
        assert_eq!(flush_edit_buffers(&mut state.editor_mut()), Ok(()));
        assert_eq!(state.draft.row.parameters["value"], meas(10_000.0, "ohm"));

        let mut enter_state = state_with("value", ParamValue::Number(4.7));
        enter_state
            .gui
            .params_prefix
            .insert("value".into(), SiPrefix::Kilo);
        set_measurement_buf(
            &mut enter_state.editor_mut(),
            "value".into(),
            "10".into(),
            Some(res.clone()),
        );
        commit_measurement(&mut enter_state.editor_mut(), "value".into(), "ohm".into());
        assert_eq!(
            enter_state.draft.row.parameters["value"],
            state.draft.row.parameters["value"]
        );

        let mut negative = state_with("value", ParamValue::Number(4.7));
        set_measurement_buf(
            &mut negative.editor_mut(),
            "value".into(),
            "-5".into(),
            Some(res),
        );
        let err = flush_edit_buffers(&mut negative.editor_mut()).unwrap_err();
        assert!(err.contains("negative not allowed"), "{err}");
        assert_eq!(
            negative.draft.row.parameters["value"],
            ParamValue::Number(4.7)
        );

        let mut zero = state_with("value", ParamValue::Number(1e-7));
        set_measurement_buf(
            &mut zero.editor_mut(),
            "value".into(),
            "0".into(),
            Some(slot("value", "F")),
        );
        let err = flush_edit_buffers(&mut zero.editor_mut()).unwrap_err();
        assert!(err.contains("zero not allowed"), "{err}");
        assert_eq!(zero.draft.row.parameters["value"], ParamValue::Number(1e-7));
    }

    /// Enter on a slot value the field cannot express rewrites nothing: an
    /// unknown unit, a prefix the slot unit lacks, a plain number.
    #[test]
    fn enter_on_a_slot_value_the_field_cannot_express_rewrites_nothing() {
        let cases = [
            (meas(4.7, "meg"), slot("value", "ohm"), "ohm"),
            (meas(4.7, "kV"), slot("value", "F"), "F"),
            (ParamValue::Number(4.7), slot("value", "ohm"), "ohm"),
        ];
        for (stored, slot, unit) in cases {
            let mut state = state_with("value", stored.clone());
            let seed = signex_library::slot_field_seed(
                &stored,
                &signex_library::slot_unit(&slot).unwrap(),
            )
            .0;
            set_measurement_buf(&mut state.editor_mut(), "value".into(), seed, Some(slot));
            commit_measurement(&mut state.editor_mut(), "value".into(), unit.into());
            assert_eq!(state.draft.row.parameters["value"], stored);
            assert!(!state.draft.dirty, "{stored:?}");
            assert!(state.gui.params_error.is_empty(), "{stored:?}");
        }
    }

    /// A unit change on a free parameter keeps the number as shown and
    /// says the value is reinterpreted; re-picking the same unit says nothing.
    #[test]
    fn a_unit_change_says_the_value_is_reinterpreted() {
        let mut state = state_with("gain", meas(4.7, "kΩ"));
        pick_unit(&mut state.editor_mut(), "gain".into(), "%".into());
        assert!(
            state.gui.params_error.is_empty(),
            "a notice is not a refusal"
        );
        let note = state.gui.params_note.get("gain").expect("a notice");
        assert!(note.contains("reinterpreted"), "{note}");
        let mut same = state_with("gain", meas(4.7, "kΩ"));
        pick_unit(&mut same.editor_mut(), "gain".into(), "ohm".into());
        assert!(same.gui.params_note.is_empty());
    }

    /// Picking a prefix with nothing typed commits the number the field
    /// shows, also for a slot that holds a plain number or an unknown
    /// unit, like the Edit Component Details modal does.
    #[test]
    fn a_prefix_pick_on_a_slot_number_or_unknown_unit_is_stored() {
        for stored in [ParamValue::Number(4.7), meas(4.7, "meg")] {
            let mut state = state_with("value", stored.clone());
            pick_prefix(
                &mut state.editor_mut(),
                "value".into(),
                "ohm".into(),
                SiPrefix::Kilo,
                Some(slot("value", "ohm")),
            );
            assert_eq!(
                state.draft.row.parameters["value"],
                meas(4700.0, "ohm"),
                "{stored:?}"
            );
            assert!(state.draft.dirty, "{stored:?}");
            assert!(state.gui.params_edit_buf.is_empty());
            assert!(state.editor().has_unsaved_edits());
        }
    }

    /// #1756: half-typed text in the new-parameter name and the pin-override
    /// buffer bumps the edit epoch, so a reload read started before it is
    /// dropped as stale; it does not dirty the preview.
    #[test]
    fn half_typed_name_and_override_text_count_as_edits() {
        let mut state = fixture();
        let start = state.draft.edit_epoch;
        super::super::apply_inline_edit(
            &mut state.editor_mut(),
            crate::library::messages::EditorMsg::ParamNewNameChanged("Tol".into()),
        );
        assert_eq!(state.draft.edit_epoch, start + 1);
        assert!(!state.draft.dirty);

        super::super::apply_inline_edit(
            &mut state.editor_mut(),
            crate::library::messages::EditorMsg::PinMapOpenOverrideEdit("1".into()),
        );
        let opened = state.draft.edit_epoch;
        super::super::apply_inline_edit(
            &mut state.editor_mut(),
            crate::library::messages::EditorMsg::PinMapOverrideBufChanged {
                pin: "1".into(),
                value: "A".into(),
            },
        );
        assert_eq!(state.draft.edit_epoch, opened + 1);
        // A row that is not open takes nothing and is no edit.
        super::super::apply_inline_edit(
            &mut state.editor_mut(),
            crate::library::messages::EditorMsg::PinMapOverrideBufChanged {
                pin: "2".into(),
                value: "B".into(),
            },
        );
        assert_eq!(state.draft.edit_epoch, opened + 1);
        assert!(!state.draft.dirty);
    }
}
