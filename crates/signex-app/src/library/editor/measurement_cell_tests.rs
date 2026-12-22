//! The Parameters tab's measurement cell is the Edit Component dialog's
//! joined slot with the unit menu (#2573).

use super::*;
use crate::library::component_preview::apply_inline_edit;
use crate::library::state::ComponentPreviewState;
use iced::Size;
use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
    ParamKind, ParamMap, PlmReserved, PrimitiveRef,
};
use std::path::PathBuf;
use uuid::Uuid;

const WINDOW: Size = Size::new(600.0, 200.0);

fn editor_with(name: &str, value: ParamValue) -> ComponentPreviewState {
    let lib_id = Uuid::now_v7();
    let mut parameters = ParamMap::new();
    parameters.insert(name.into(), value);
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
        symbol_ref: PrimitiveRef::new(lib_id, Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "ACM-001"),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters,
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

fn ohms(value: f64) -> ParamValue {
    ParamValue::Measurement {
        value,
        unit: "ohm".into(),
    }
}

fn slot(name: &str, unit: &str) -> ParamSlot {
    ParamSlot {
        name: name.into(),
        kind: ParamKind::Measurement,
        unit: Some(unit.into()),
        allow_zero: false,
        allow_negative: false,
        display_plus_minus: false,
    }
}

/// The editor's address: the library and table are the editor map's key,
/// not part of the editor state.
fn address(state: &ComponentPreviewState) -> EditorAddress {
    EditorAddress::new(
        PathBuf::from("test.snxlib"),
        "generics".into(),
        signex_library::RowId(state.draft.row.row_id),
    )
}

fn texts(
    state: &ComponentPreviewState,
    unit: Option<&str>,
    slot: Option<&ParamSlot>,
) -> Vec<String> {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let address = address(state);
    let unit = unit.map(str::to_string);
    let cell = view(
        state.editor(),
        "value",
        unit,
        slot,
        &tokens,
        &i18n,
        &address,
    );
    crate::layout_probe::lay_out_texts(cell, WINDOW)
        .into_iter()
        .map(|t| t.text)
        .collect()
}

fn click(
    state: &ComponentPreviewState,
    unit: Option<&str>,
    slot: Option<&ParamSlot>,
    label: &str,
) -> Vec<EditorMsg> {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let address = address(state);
    let unit = unit.map(str::to_string);
    let cell = view(
        state.editor(),
        "value",
        unit,
        slot,
        &tokens,
        &i18n,
        &address,
    );
    crate::layout_probe::messages_on_click(cell, WINDOW, label)
        .into_iter()
        .filter_map(|m| match m {
            LibraryMessage::EditorEvent { msg, .. } => Some(msg),
            _ => None,
        })
        .collect()
}

/// Old: a prefix picker beside the number and a unit picker in the Unit
/// column. New: one control right of the number, as in the dialog.
#[test]
fn each_row_gets_the_dialogs_one_segment() {
    let ohm = slot("value", "ohm");
    let pct = slot("tolerance", "%");
    let no_unit = ParamSlot {
        unit: None,
        ..slot("value", "")
    };
    assert_eq!(segment_of(Some(&ohm), "ohm"), Segment::Prefixes(Unit::Ohm));
    assert_eq!(segment_of(Some(&pct), "%"), Segment::Label("%".into()));
    assert_eq!(segment_of(None, "ohm"), Segment::Menu(Some(Unit::Ohm)));
    assert_eq!(segment_of(None, ""), Segment::Menu(None));
    assert_eq!(
        segment_of(None, "furlong"),
        Segment::Label("furlong".into())
    );
    assert_eq!(
        segment_of(Some(&no_unit), "ohm"),
        Segment::Prefixes(Unit::Ohm)
    );
    assert_eq!(segment_of(Some(&no_unit), ""), Segment::Nothing);
}

/// A custom row's face reads prefix and unit joined, and opens the menu.
#[test]
fn a_custom_row_face_names_prefix_and_unit_and_opens_the_menu() {
    let state = editor_with("value", ohms(4700.0));
    let shown = texts(&state, Some("ohm"), None);
    assert!(shown.iter().any(|t| t == "kΩ"), "{shown:?}");
    let sent = click(&state, Some("ohm"), None, "kΩ");
    assert!(
        matches!(sent.as_slice(), [EditorMsg::ParamUnitMenuOpened { name }] if name == "value"),
        "{sent:?}"
    );
}

/// A template slot's face is its Prefix menu, opened the same way.
#[test]
fn a_template_slot_face_opens_its_prefix_menu() {
    let state = editor_with("value", ohms(10_000.0));
    let ohm = slot("value", "ohm");
    let shown = texts(&state, Some("ohm"), Some(&ohm));
    assert!(shown.iter().any(|t| t == "kΩ"), "{shown:?}");
    let sent = click(&state, Some("ohm"), Some(&ohm), "kΩ");
    assert!(
        matches!(sent.as_slice(), [EditorMsg::ParamUnitMenuOpened { name }] if name == "value"),
        "{sent:?}"
    );
}

/// A fixed unit without prefixes is a read-only label in the slot.
#[test]
fn a_fixed_unit_without_prefixes_is_a_label() {
    let state = editor_with(
        "value",
        ParamValue::Measurement {
            value: 1.0,
            unit: "%".into(),
        },
    );
    let pct = slot("value", "%");
    let shown = texts(&state, Some("%"), Some(&pct));
    assert!(shown.iter().any(|t| t == "%"), "{shown:?}");
    assert!(click(&state, Some("%"), Some(&pct), "%").is_empty());
}

/// The menu opens on its face and closes on a dismiss, a prefix pick or
/// a unit pick.
#[test]
fn the_menu_closes_on_a_dismiss_or_a_pick() {
    let mut state = editor_with("value", ohms(4700.0));
    let open = |state: &mut ComponentPreviewState| {
        let name = "value".to_string();
        apply_inline_edit(
            &mut state.editor_mut(),
            EditorMsg::ParamUnitMenuOpened { name },
        );
        assert_eq!(state.gui.params_unit_menu.as_deref(), Some("value"));
    };
    open(&mut state);
    apply_inline_edit(&mut state.editor_mut(), EditorMsg::ParamUnitMenuDismissed);
    assert_eq!(state.gui.params_unit_menu, None);

    open(&mut state);
    let prefix = EditorMsg::ParamPrefixPicked {
        name: "value".into(),
        unit: "ohm".into(),
        prefix: SiPrefix::Mega,
        slot: None,
    };
    apply_inline_edit(&mut state.editor_mut(), prefix);
    assert_eq!(state.gui.params_unit_menu, None);
    let stored = state.draft.row.parameters.get("value");
    assert!(
        matches!(stored, Some(ParamValue::Measurement { value, unit })
            if (value - 4.7e6).abs() < 1.0 && unit == "ohm"),
        "{stored:?}"
    );

    open(&mut state);
    let unit = EditorMsg::ParamUnitPicked {
        name: "value".into(),
        unit: "F".into(),
    };
    apply_inline_edit(&mut state.editor_mut(), unit);
    assert_eq!(state.gui.params_unit_menu, None);
}

/// The editor messages `cell()` sends when its number is clicked and the
/// keypad's decimal key is pressed on a comma layout (#2182).
fn keypad_decimal_messages<'a>(
    cell: impl Fn() -> iced::Element<'a, LibraryMessage>,
) -> Vec<EditorMsg> {
    crate::keypad_probe::keypad_decimal_into(cell)
        .into_iter()
        .filter_map(|m| match m {
            LibraryMessage::EditorEvent { msg, .. } => Some(msg),
            _ => None,
        })
        .collect()
}

/// #2182: on a comma layout the keypad's decimal key types `.` in a
/// measurement parameter's number.
#[test]
fn the_keypad_decimal_key_types_a_point_in_a_measurement() {
    let mut state = editor_with("value", ohms(1.0));
    state
        .gui
        .params_edit_buf
        .insert("value".into(), "77".into());
    let ohm = slot("value", "ohm");
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let address = address(&state);
    let messages = keypad_decimal_messages(|| {
        view(
            state.editor(),
            "value",
            Some("ohm".to_string()),
            Some(&ohm),
            &tokens,
            &i18n,
            &address,
        )
    });
    let typed = crate::keypad_probe::last_typed(messages, |m| match m {
        EditorMsg::ParamSetMeasurementBuf { buf, .. } => Some(buf),
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}

/// #2182: on a comma layout the keypad's decimal key types `.` in a number
/// parameter.
#[test]
fn the_keypad_decimal_key_types_a_point_in_a_number_parameter() {
    let state = editor_with("count", ParamValue::Number(77.0));
    let library = crate::library::state::LibraryState::default();
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    // The Parameters section as the editor draws it, the number in its row.
    let messages = crate::keypad_probe::keypad_decimal_in(
        || {
            crate::library::editor::params::view(
                state.editor(),
                &library,
                &tokens,
                &i18n,
                address(&state),
            )
        },
        Size::new(900.0, 800.0),
        "77",
    );
    let typed = crate::keypad_probe::last_typed(messages, |m| match m {
        LibraryMessage::EditorEvent {
            msg: EditorMsg::ParamSetNumberBuf { buf, .. },
            ..
        } => Some(buf),
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
