//! A selected object and its name in an `ids` list are each other's inverse,
//! and a text that is not there has none (#2326).

use signex_types::schematic::{Point, SchematicSheet, Symbol};

use super::*;

const PART: Uuid = Uuid::from_u128(1);
const PORT: Uuid = Uuid::from_u128(2);
const BARE: Uuid = Uuid::from_u128(3);
const TEXT: Uuid = Uuid::from_u128(4);

fn engine() -> Engine {
    let drawn = Symbol::default().new_field_text("Any", TEXT).text;
    let with_texts = |uuid| Symbol {
        uuid,
        ref_text: Some(drawn.clone()),
        val_text: Some(drawn.clone()),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    let mut part = with_texts(PART);
    part.fields.insert("Tolerance".into(), "1%".into());
    let tolerance = part.new_field_text("Tolerance", TEXT);
    part.field_texts.push(tolerance);
    let port = Symbol {
        is_power: true,
        ..with_texts(PORT)
    };
    let bare = Symbol {
        ref_text: None,
        val_text: None,
        ..with_texts(BARE)
    };
    let sheet = SchematicSheet {
        uuid: Uuid::from_u128(0xa),
        symbols: vec![part, port, bare],
        ..Default::default()
    };
    Engine::new(sheet).expect("engine")
}

fn text(part: Uuid, which: PartText) -> SheetTarget {
    SheetTarget::PartText { part, which }
}

#[test]
fn a_selected_text_is_named_by_its_part_and_the_name_finds_it() {
    let engine = engine();
    for (uuid, kind, target) in [
        (PART, SelectedKind::Symbol, SheetTarget::Object(PART)),
        (
            PART,
            SelectedKind::SymbolRefField,
            text(PART, PartText::Designator),
        ),
        (
            PART,
            SelectedKind::SymbolValField,
            text(PART, PartText::Value),
        ),
        (
            TEXT,
            SelectedKind::SymbolParamField,
            text(PART, PartText::Parameter("Tolerance".into())),
        ),
    ] {
        let item = SelectedItem::new(uuid, kind);
        assert_eq!(target_of(&engine, &item), Some(target.clone()));
        let found = named_items(&engine, std::slice::from_ref(&target));
        assert_eq!(found.ok(), Some(vec![item]), "{target}");
    }
}

#[test]
fn a_text_that_is_not_drawn_or_is_fixed_to_a_port_has_no_name() {
    let engine = engine();
    for part in [PORT, BARE, Uuid::from_u128(0xff)] {
        for kind in [SelectedKind::SymbolRefField, SelectedKind::SymbolValField] {
            assert_eq!(target_of(&engine, &SelectedItem::new(part, kind)), None);
        }
        let named = [text(part, PartText::Value)];
        assert!(named_items(&engine, &named).is_err(), "{}", named[0]);
    }
    let no_such = [text(PART, PartText::Parameter("Voltage".into()))];
    assert!(named_items(&engine, &no_such).is_err());
}
