//! `Command::SetSymbolTextProp` (#4070): a part's designator or value text
//! set whole, one undo step; a power port's text stays fixed to the port, a
//! locked part refuses it and a non-finite number is refused.

use crate::test_support::test_sheet;
use crate::{Command, Engine, EngineError, SymbolTextField};
use signex_types::schematic::{HAlign, Point, Symbol, TextProp, VAlign};
use uuid::Uuid;

const PART: u128 = 1;
const PORT: u128 = 2;

fn engine() -> Engine {
    let mut sheet = test_sheet();
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(PART),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    });
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(PORT),
        reference: "#PWR01".into(),
        value: "VCC".into(),
        is_power: true,
        position: Point::new(40.0, 10.0),
        ..Default::default()
    });
    Engine::new(sheet).unwrap()
}

fn text() -> TextProp {
    TextProp {
        position: Point::new(12.0, 8.0),
        rotation: 90.0,
        font_size: 2.0,
        font_family: Some("Roboto".into()),
        style: Default::default(),
        justify_h: HAlign::Right,
        justify_v: VAlign::Top,
        hidden: true,
    }
}

fn set(id: u128, field: SymbolTextField, text: TextProp) -> Command {
    Command::SetSymbolTextProp {
        symbol_id: Uuid::from_u128(id),
        field,
        text,
    }
}

#[test]
fn the_designator_and_the_value_text_are_each_one_undo_step() {
    let mut engine = engine();
    let before = engine.document().symbols[0].clone();
    let set_ref = set(PART, SymbolTextField::Reference, text());
    assert!(engine.execute(set_ref.clone()).unwrap().changed);
    assert_eq!(engine.document().symbols[0].ref_text, Some(text()));
    assert!(
        !engine.execute(set_ref).unwrap().changed,
        "the same text again is no change"
    );
    let set_val = set(PART, SymbolTextField::Value, text());
    assert!(engine.execute(set_val).unwrap().changed);
    assert_eq!(engine.document().symbols[0].val_text, Some(text()));

    engine.undo().unwrap();
    assert_eq!(engine.document().symbols[0].val_text, before.val_text);
    assert_eq!(engine.document().symbols[0].ref_text, Some(text()));
    engine.undo().unwrap();
    assert_eq!(engine.document().symbols[0], before);
}

#[test]
fn a_power_port_keeps_its_fixed_text() {
    let mut engine = engine();
    let set_val = set(PORT, SymbolTextField::Value, text());
    assert!(!engine.execute(set_val).unwrap().changed);
    assert!(!engine.can_undo());
}

#[test]
fn a_non_finite_or_empty_size_is_refused() {
    let mut engine = engine();
    let mut bad = text();
    bad.rotation = f64::INFINITY;
    let err = engine
        .execute(set(PART, SymbolTextField::Reference, bad))
        .unwrap_err();
    assert!(matches!(err, EngineError::NonFiniteCoordinate), "{err:?}");
    let mut empty = text();
    empty.font_size = 0.0;
    let set_ref = set(PART, SymbolTextField::Reference, empty);
    assert!(!engine.execute(set_ref).unwrap().changed);
    assert!(!engine.can_undo());
}

#[test]
fn a_locked_part_refuses_a_text_change() {
    let mut engine = engine();
    engine
        .execute(Command::SetSymbolLocked {
            symbol_id: Uuid::from_u128(PART),
            locked: true,
        })
        .unwrap();
    let set_ref = set(PART, SymbolTextField::Reference, text());
    let err = engine.execute(set_ref).unwrap_err();
    assert!(matches!(err, EngineError::ItemLocked { .. }), "{err:?}");
}
