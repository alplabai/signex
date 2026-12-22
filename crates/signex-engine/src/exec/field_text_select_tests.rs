//! A part's parameter text selected on its own (#4070): moved and turned
//! by its own id, one undo step each; the place it was dragged to follows a
//! later turn and mirror of its part; a locked part holds it; a rename keeps
//! it under the new name.

use crate::rubber_band_tests::{lib_pin, lib_symbol};
use crate::test_support::test_sheet;
use crate::{Command, Engine, EngineError, MirrorAxis, SelectionTransform};
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SelectedItem, SelectedKind, Symbol, SymbolFieldText};
use uuid::Uuid;

const PART: u128 = 1;
const TEXT: u128 = 0x4070;

/// A part at (10, 10) showing its Tolerance at (13, 11). Its library body is
/// on the sheet, so a turn of the part runs the autoplacer.
fn engine_with_text() -> Engine {
    let mut sheet = test_sheet();
    let body = lib_symbol("R", vec![lib_pin("1", -5.0), lib_pin("2", 5.0)]);
    sheet.lib_symbols.insert("R".to_string(), body);
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(PART),
        lib_id: "R".into(),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let mut text = symbol.new_field_text("Tolerance", Uuid::from_u128(TEXT));
    text.text.position = Point::new(13.0, 11.0);
    symbol.field_texts.push(text);
    sheet.symbols.push(symbol);
    Engine::new(sheet).unwrap()
}

fn part(engine: &Engine) -> &Symbol {
    &engine.document().symbols[0]
}

fn text(engine: &Engine) -> &SymbolFieldText {
    &part(engine).field_texts[0]
}

fn the_text() -> Vec<SelectedItem> {
    vec![SelectedItem::new(
        Uuid::from_u128(TEXT),
        SelectedKind::SymbolParamField,
    )]
}

fn move_text(engine: &mut Engine, dx: f64, dy: f64) -> Result<bool, EngineError> {
    let result = engine.execute(Command::MoveSelection {
        items: the_text(),
        dx,
        dy,
        keep_wires: false,
        wiring: DragWiringMode::Auto,
    })?;
    Ok(result.changed)
}

fn transform_part(engine: &mut Engine, transform: SelectionTransform) {
    let part = SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol);
    engine
        .execute(Command::TransformSelection {
            items: vec![part],
            centre: Point::new(10.0, 10.0),
            transform,
            keep_wires: false,
        })
        .unwrap();
}

#[test]
fn a_parameter_text_moves_on_its_own_and_undo_puts_it_back() {
    let mut engine = engine_with_text();
    let before = text(&engine).clone();
    assert!(move_text(&mut engine, 2.5, -1.25).unwrap());
    assert_eq!(text(&engine).text.position, Point::new(15.5, 9.75));
    assert_eq!(text(&engine).uuid, before.uuid);
    assert_eq!(part(&engine).position, Point::new(10.0, 10.0));
    engine.undo().unwrap();
    assert_eq!(*text(&engine), before);
    assert!(!engine.can_undo());
}

#[test]
fn a_parameter_text_turns_on_its_own_and_marks_the_part_user_placed() {
    let mut engine = engine_with_text();
    let changed = engine
        .execute(Command::RotateSelection {
            items: the_text(),
            angle_degrees: 90.0,
            keep_wires: false,
        })
        .unwrap()
        .changed;
    assert!(changed);
    assert_eq!(text(&engine).text.rotation, 90.0);
    assert_eq!(text(&engine).text.position, Point::new(13.0, 11.0));
    assert_eq!(part(&engine).rotation, 0.0);
    assert!(part(&engine).fields_user_placed);
    engine.undo().unwrap();
    assert_eq!(text(&engine).text.rotation, 0.0);
}

#[test]
fn a_dragged_text_keeps_its_place_through_a_turn_and_a_mirror_of_its_part() {
    let mut engine = engine_with_text();
    move_text(&mut engine, 1.0, 0.0).unwrap();
    // (4, 1) from the part turns clockwise to (-1, 4).
    transform_part(&mut engine, SelectionTransform::RotateClockwise);
    assert_eq!(text(&engine).text.position, Point::new(9.0, 14.0));
    // Top to bottom about the part: (-1, 4) to (-1, -4).
    transform_part(
        &mut engine,
        SelectionTransform::Mirror(MirrorAxis::Vertical),
    );
    assert_eq!(text(&engine).text.position, Point::new(9.0, 6.0));
    assert_eq!(text(&engine).uuid, Uuid::from_u128(TEXT));
    assert!(part(&engine).fields_user_placed);
}

/// The control of the test above: a text nobody dragged is left to the
/// autoplacer, which restacks it when the part turns.
#[test]
fn an_undragged_text_is_restacked_when_its_part_turns() {
    let mut engine = engine_with_text();
    transform_part(&mut engine, SelectionTransform::RotateClockwise);
    assert!(!part(&engine).fields_user_placed);
    assert_ne!(text(&engine).text.position, Point::new(9.0, 13.0));
}

#[test]
fn a_locked_part_holds_its_parameter_text() {
    let mut engine = engine_with_text();
    engine
        .execute(Command::SetSymbolLocked {
            symbol_id: Uuid::from_u128(PART),
            locked: true,
        })
        .unwrap();
    let err = move_text(&mut engine, 1.0, 0.0).unwrap_err();
    assert!(matches!(err, EngineError::ItemLocked { .. }), "{err:?}");
    assert_eq!(text(&engine).text.position, Point::new(13.0, 11.0));
}

#[test]
fn the_text_selected_alone_lists_its_own_settings() {
    let engine = engine_with_text();
    let details = engine.describe_single_selection(&the_text()).unwrap();
    let row = |key: &str| {
        (details.info.iter())
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(details.selected_kind, SelectedKind::SymbolParamField);
    assert_eq!(row("Type").as_deref(), Some("Parameter Field"));
    assert_eq!(row("Parameter").as_deref(), Some("Tolerance"));
    assert_eq!(row("Text").as_deref(), Some("1%"));
    assert_eq!(row("Visible").as_deref(), Some("Yes"));
}

fn rename(engine: &mut Engine, from: &str, to: &str) -> bool {
    engine
        .execute(Command::RenameSymbolField {
            symbol_id: Uuid::from_u128(PART),
            from: from.into(),
            to: to.into(),
        })
        .unwrap()
        .changed
}

#[test]
fn a_rename_keeps_the_text_under_the_new_name_and_undo_restores_it() {
    let mut engine = engine_with_text();
    let mut styled = text(&engine).clone();
    styled.show_name = true;
    styled.text.rotation = 90.0;
    styled.text.font_size = 2.0;
    styled.text.font_family = Some("Roboto".into());
    engine
        .execute(Command::SetSymbolFieldText {
            symbol_id: Uuid::from_u128(PART),
            name: "Tolerance".into(),
            text: Some(styled.clone()),
        })
        .unwrap();
    assert!(rename(&mut engine, "Tolerance", "Tol"));
    let renamed = text(&engine).clone();
    assert_eq!(renamed.name, "Tol");
    assert_eq!(
        SymbolFieldText {
            name: "Tolerance".into(),
            ..renamed
        },
        styled
    );
    assert_eq!(
        part(&engine).fields.get("Tol").map(String::as_str),
        Some("1%")
    );
    assert!(!part(&engine).fields.contains_key("Tolerance"));
    assert!(part(&engine).shows_field_text("Tol"));
    engine.undo().unwrap();
    assert_eq!(*text(&engine), styled);
    assert!(part(&engine).fields.contains_key("Tolerance"));
}

#[test]
fn a_rename_onto_a_taken_or_reserved_name_changes_nothing() {
    let mut engine = engine_with_text();
    engine
        .execute(Command::SetSymbolField {
            symbol_id: Uuid::from_u128(PART),
            key: "Power".into(),
            value: "0.1W".into(),
        })
        .unwrap();
    assert!(!rename(&mut engine, "Tolerance", "Power"));
    assert!(!rename(&mut engine, "Tolerance", "Value"));
    assert!(!rename(&mut engine, "Gone", "Other"));
    assert_eq!(text(&engine).name, "Tolerance");
}

/// A parameter text's id is in the sheet's id space: a new text or a placed
/// part may not reuse one, and restyling a text keeps its own.
#[test]
fn a_text_id_already_in_the_sheet_is_refused() {
    let mut engine = engine_with_text();
    let taken = Uuid::from_u128(TEXT);
    engine
        .execute(Command::SetSymbolField {
            symbol_id: Uuid::from_u128(PART),
            key: "Power".into(),
            value: "0.1W".into(),
        })
        .unwrap();
    let power = part(&engine).new_field_text("Power", taken);
    let err = engine
        .execute(Command::SetSymbolFieldText {
            symbol_id: Uuid::from_u128(PART),
            name: "Power".into(),
            text: Some(power),
        })
        .unwrap_err();
    assert!(
        matches!(err, EngineError::IdInUse(id) if id == taken),
        "{err:?}"
    );
    let mut own = text(&engine).clone();
    own.text.font_size = 2.0;
    let restyled = engine
        .execute(Command::SetSymbolFieldText {
            symbol_id: Uuid::from_u128(PART),
            name: "Tolerance".into(),
            text: Some(own),
        })
        .unwrap();
    assert!(restyled.changed);
    let mut copy = part(&engine).clone();
    copy.uuid = Uuid::from_u128(99);
    copy.reference = "R2".into();
    let err = engine
        .execute(Command::PlaceSymbol { symbol: copy })
        .unwrap_err();
    assert!(
        matches!(err, EngineError::IdInUse(id) if id == taken),
        "{err:?}"
    );
}
