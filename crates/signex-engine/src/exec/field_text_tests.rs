//! `Command::SetSymbolFieldText` (#4070): show, hide and restyle a
//! parameter's text, each one undo step; the text moves, turns and mirrors
//! with its part and goes when its parameter goes.

use crate::test_support::test_sheet;
use crate::{Command, Engine, EngineError, MirrorAxis, PlacementPayload, SelectionTransform};
use signex_types::corner::DragWiringMode;
use signex_types::object_id::IdSource;
use signex_types::schematic::{
    Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, SymbolFieldText,
};
use uuid::Uuid;

const PART: u128 = 1;

fn engine_with_part() -> Engine {
    let mut sheet = test_sheet();
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(PART),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    sheet.symbols.push(symbol);
    Engine::new(sheet).unwrap()
}

fn part(engine: &Engine) -> &Symbol {
    &engine.document().symbols[0]
}

fn shown(engine: &Engine) -> SymbolFieldText {
    part(engine).new_field_text("Tolerance", Uuid::from_u128(0x4070))
}

fn set(name: &str, text: Option<SymbolFieldText>) -> Command {
    Command::SetSymbolFieldText {
        symbol_id: Uuid::from_u128(PART),
        name: name.into(),
        text,
    }
}

fn the_part() -> Vec<SelectedItem> {
    vec![SelectedItem::new(
        Uuid::from_u128(PART),
        SelectedKind::Symbol,
    )]
}

#[test]
fn showing_a_parameter_is_one_undo_step() {
    let mut engine = engine_with_part();
    let text = shown(&engine);
    assert!(
        engine
            .execute(set("Tolerance", Some(text.clone())))
            .unwrap()
            .changed
    );
    assert_eq!(part(&engine).field_texts, vec![text.clone()]);
    assert!(
        !engine
            .execute(set("Tolerance", Some(text)))
            .unwrap()
            .changed
    );
    engine.undo().unwrap();
    assert!(part(&engine).field_texts.is_empty());
    engine.redo().unwrap();
    assert!(part(&engine).shows_field_text("Tolerance"));
}

#[test]
fn hiding_keeps_the_place_and_none_takes_the_text_away() {
    let mut engine = engine_with_part();
    let mut text = shown(&engine);
    engine
        .execute(set("Tolerance", Some(text.clone())))
        .unwrap();
    text.text.hidden = true;
    assert!(
        engine
            .execute(set("Tolerance", Some(text.clone())))
            .unwrap()
            .changed
    );
    assert_eq!(part(&engine).field_texts, vec![text]);
    assert!(engine.execute(set("Tolerance", None)).unwrap().changed);
    assert!(part(&engine).field_texts.is_empty());
}

#[test]
fn a_parameter_the_part_lacks_takes_no_text() {
    let mut engine = engine_with_part();
    let text = part(&engine).new_field_text("Gone", Uuid::from_u128(2));
    assert!(!engine.execute(set("Gone", Some(text))).unwrap().changed);
    assert!(!engine.can_undo());
}

#[test]
fn a_non_finite_text_is_refused() {
    let mut engine = engine_with_part();
    let mut text = shown(&engine);
    text.text.position.x = f64::NAN;
    let err = engine.execute(set("Tolerance", Some(text))).unwrap_err();
    assert!(matches!(err, EngineError::NonFiniteCoordinate), "{err:?}");
}

#[test]
fn a_locked_part_refuses_a_text_change() {
    let mut engine = engine_with_part();
    engine
        .execute(Command::SetSymbolLocked {
            symbol_id: Uuid::from_u128(PART),
            locked: true,
        })
        .unwrap();
    let text = shown(&engine);
    let err = engine.execute(set("Tolerance", Some(text))).unwrap_err();
    assert!(matches!(err, EngineError::ItemLocked { .. }), "{err:?}");
}

#[test]
fn the_text_moves_with_its_part_and_undo_puts_it_back() {
    let mut engine = engine_with_part();
    let text = shown(&engine);
    engine
        .execute(set("Tolerance", Some(text.clone())))
        .unwrap();
    engine
        .execute(Command::MoveSelection {
            items: the_part(),
            dx: 2.54,
            dy: -5.08,
            keep_wires: false,
            wiring: DragWiringMode::Auto,
        })
        .unwrap();
    let moved = part(&engine).field_texts[0].text.position;
    assert_eq!(moved.x, text.text.position.x + 2.54);
    assert_eq!(moved.y, text.text.position.y - 5.08);
    engine.undo().unwrap();
    assert_eq!(part(&engine).field_texts, vec![text]);
}

#[test]
fn the_text_mirrors_about_the_centre_with_its_part() {
    let mut engine = engine_with_part();
    let text = shown(&engine);
    engine
        .execute(set("Tolerance", Some(text.clone())))
        .unwrap();
    let centre = Point::new(10.0, 10.0);
    engine
        .execute(Command::TransformSelection {
            items: the_part(),
            centre,
            transform: SelectionTransform::Mirror(MirrorAxis::Vertical),
            keep_wires: false,
        })
        .unwrap();
    let at = part(&engine).field_texts[0].text.position;
    // Three text heights below the anchor before, three above it after.
    assert_eq!(text.text.position, Point::new(10.0, 10.0 + 3.0 * 1.27));
    assert!(
        (at.x - 10.0).abs() < 1e-9 && (at.y - 6.19).abs() < 1e-9,
        "{at:?}"
    );
    engine.undo().unwrap();
    assert_eq!(part(&engine).field_texts, vec![text]);
}

fn turned(transform: SelectionTransform) -> Point {
    let mut engine = engine_with_part();
    let mut text = shown(&engine);
    text.text.position = Point::new(13.0, 11.0);
    engine.execute(set("Tolerance", Some(text))).unwrap();
    engine
        .execute(Command::TransformSelection {
            items: the_part(),
            centre: Point::new(10.0, 10.0),
            transform,
            keep_wires: false,
        })
        .unwrap();
    part(&engine).field_texts[0].text.position
}

#[test]
fn the_text_turns_about_the_centre_with_its_part() {
    // (3, 1) from the centre turns to (-1, 3) clockwise, (1, -3) back.
    assert_eq!(
        turned(SelectionTransform::RotateClockwise),
        Point::new(9.0, 13.0)
    );
    assert_eq!(
        turned(SelectionTransform::RotateCounterclockwise),
        Point::new(11.0, 7.0)
    );
}

struct IdsFrom(u128);

impl IdSource for IdsFrom {
    fn next_id(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_u128(self.0)
    }
}

#[test]
fn a_pasted_part_gives_its_text_a_new_id_and_the_paste_offset() {
    let mut engine = engine_with_part();
    let text = shown(&engine);
    engine
        .execute(set("Tolerance", Some(text.clone())))
        .unwrap();
    let mut fragment = SchematicSheet::default();
    fragment.symbols.push(part(&engine).clone());
    let commands = PlacementPayload::new(fragment)
        .place_commands(Point::new(5.08, 2.54), &mut IdsFrom(0x9000))
        .unwrap();
    engine.execute_batch(commands).unwrap();
    let copy = &engine.document().symbols[1].field_texts[0];
    assert_ne!(copy.uuid, text.uuid);
    let p = text.text.position;
    assert_eq!(copy.text.position, Point::new(p.x + 5.08, p.y + 2.54));
}

#[test]
fn removing_the_parameter_removes_its_text_in_the_same_step() {
    let mut engine = engine_with_part();
    let text = shown(&engine);
    engine
        .execute(set("Tolerance", Some(text.clone())))
        .unwrap();
    engine
        .execute(Command::RemoveSymbolField {
            symbol_id: Uuid::from_u128(PART),
            key: "Tolerance".into(),
        })
        .unwrap();
    assert!(part(&engine).field_texts.is_empty());
    engine.undo().unwrap();
    assert_eq!(part(&engine).field_texts, vec![text]);
    assert!(part(&engine).fields.contains_key("Tolerance"));
}
