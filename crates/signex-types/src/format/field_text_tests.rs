//! Parameter texts on the sheet (#4070): `field_texts` rides in
//! `[extras.symbols.<uuid>]` only when a part has one, and writes
//! `snxsch/1.14`; a sheet without one saves as it did before.

use super::tests::empty_sheet;
use super::*;
use crate::project::ProjectLibSymbols;
use crate::schematic::{
    HAlign, LibSymbol, Point, SchematicSheet, Symbol, SymbolFieldText, TextProp, VAlign,
};

fn prop(x: f64, y: f64) -> TextProp {
    TextProp {
        position: Point::new(x, y),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Center,
        hidden: false,
    }
}

fn part(n: u128) -> Symbol {
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(n),
        reference: format!("R{n}"),
        value: "10k".into(),
        ref_text: Some(prop(10.0, 8.0)),
        val_text: Some(prop(10.0, 12.0)),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol.fields.insert("Power".into(), "0.1W".into());
    symbol
}

fn tolerance_text() -> SymbolFieldText {
    SymbolFieldText {
        uuid: Uuid::from_u128(0x4070),
        name: "Tolerance".into(),
        show_name: true,
        text: TextProp {
            rotation: 90.0,
            font_size: 2.0,
            font_family: Some("Inter".into()),
            style: Default::default(),
            justify_h: HAlign::Right,
            justify_v: VAlign::Bottom,
            ..prop(11.5, 14.25)
        },
    }
}

fn sheet_of(symbols: Vec<Symbol>) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.symbols = symbols;
    sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

#[test]
fn a_sheet_without_field_texts_writes_no_key_and_keeps_its_token() {
    let text = save(&sheet_of(vec![part(1), part(2)]));
    assert!(!text.contains("field_texts"), "{text}");
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

#[test]
fn showing_then_removing_a_field_text_saves_byte_for_byte_as_before() {
    let before = save(&sheet_of(vec![part(1)]));
    let mut shown = part(1);
    assert!(shown.set_field_text("Tolerance", Some(tolerance_text())));
    assert_ne!(save(&sheet_of(vec![shown.clone()])), before);
    assert!(shown.set_field_text("Tolerance", None));
    assert_eq!(save(&sheet_of(vec![shown])), before);
}

#[test]
fn a_field_text_round_trips_with_every_setting() {
    let mut symbol = part(1);
    let mut hidden = symbol.new_field_text("Power", Uuid::from_u128(0x4071));
    hidden.text.hidden = true;
    symbol.field_texts = vec![tolerance_text(), hidden];
    let sheet = sheet_of(vec![symbol.clone(), part(2)]);
    let text = save(&sheet);
    assert!(text.contains("field_texts"), "{text}");
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_FIELD_TEXTS),
        "{text}"
    );
    let back = load(&text);
    assert_eq!(back.symbols[0].field_texts, symbol.field_texts);
    assert!(back.symbols[1].field_texts.is_empty());
    assert_eq!(save(&back), text, "a second save is byte-identical");
}

/// A part whose only extra is a parameter text keeps its table.
#[test]
fn a_symbol_whose_only_extra_is_a_field_text_is_not_elided() {
    let symbol = Symbol {
        uuid: Uuid::from_u128(9),
        field_texts: vec![tolerance_text()],
        ..Default::default()
    };
    let back = load(&save(&sheet_of(vec![symbol.clone()])));
    assert_eq!(back.symbols[0].field_texts, symbol.field_texts);
}

/// The token follows the content: taking the last text off writes the lower
/// token again.
#[test]
fn the_token_follows_the_field_texts() {
    let mut symbol = part(1);
    symbol.field_texts.push(tolerance_text());
    let mut sheet = sheet_of(vec![symbol]);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_FIELD_TEXTS);
    sheet.symbols[0].field_texts.clear();
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
}

/// A build that reads up to 1.13 opens a 1.14 sheet read-only; this build
/// reads it and edits it.
#[test]
fn a_field_text_sheet_is_this_builds_own_minor() {
    assert!(SNXSCH_VERSION.readable.contains(&SNXSCH_FORMAT_FIELD_TEXTS));
    assert!(!SNXSCH_VERSION.is_newer_minor(SNXSCH_FORMAT_FIELD_TEXTS));
    let mut symbol = part(1);
    symbol.field_texts.push(tolerance_text());
    let file = SnxSchematic::parse(&save(&sheet_of(vec![symbol]))).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
}

/// A file-supplied size is clamped on load as the designator's is.
#[test]
fn an_oversize_field_text_is_clamped_on_load() {
    let mut symbol = part(1);
    let mut huge = tolerance_text();
    huge.text.font_size = 5000.0;
    symbol.field_texts.push(huge);
    let back = load(&save(&sheet_of(vec![symbol])));
    let size = back.symbols[0].field_texts[0].text.font_size;
    assert_eq!(size, super::text_size_repair::MAX_TEXT_SIZE_MM);
}

/// A project sheet with a parameter text writes 1.14 with refs only, names
/// its body holder and reads back waiting for its bodies, as a 1.6 sheet does.
#[test]
fn a_project_sheet_with_a_field_text_writes_1_14_with_refs_only() {
    let body: LibSymbol = serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "description": "1",
        "pin_name_offset": 0.5,
    }))
    .unwrap();
    let mut sheet = empty_sheet();
    let key = sheet.embed_body(body).unwrap();
    let mut symbol = part(1);
    symbol.lib_id = "L:A".into();
    symbol.body_ref = key.clone();
    symbol.field_texts.push(tolerance_text());
    sheet.symbols.push(symbol);
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("A.snxsch", &sheet)]).unwrap();
    let storage = BodyStorage::Project {
        table: &table,
        project_file: "Proj.snxprj",
    };
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(storage)
        .unwrap();
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_FIELD_TEXTS),
        "{text}"
    );
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.14 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(
        read.sheet.symbols[0].field_texts,
        sheet.symbols[0].field_texts
    );
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}
