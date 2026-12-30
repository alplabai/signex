//! A pin that lists several pads in an embedded library body (#4424) writes
//! `snxsch/1.18`; a sheet without one keeps its bytes and its lower token; a
//! refs-only save carries no body and so no 1.18; a build that reads up to
//! 1.17 opens it read-only.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol,
};

fn body(numbers: &[&str]) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:reg"}"#).unwrap();
    for (i, number) in numbers.iter().enumerate() {
        lib.pins.push(LibPin {
            unit: 0,
            body_style: 1,
            pin: Pin {
                direction: PinDirection::PowerInput,
                shape_style: PinShapeStyle::Plain,
                inside_mark: None,
                position: Point::new(-5.08, i as f64 * 2.54),
                rotation: 0.0,
                length: 2.54,
                name: format!("P{i}"),
                number: (*number).to_string(),
                visible: true,
                name_visible: true,
                number_visible: true,
            },
        });
    }
    lib
}

fn sheet_with(lib: LibSymbol) -> SchematicSheet {
    let mut sheet = empty_sheet();
    let lib_id = lib.id.clone();
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id,
        body_ref,
        ..Default::default()
    });
    sheet
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

/// Each list survives a save and a load as written, the file says 1.18 and a
/// second save is byte for byte the first.
#[test]
fn a_pad_list_round_trips_as_written_in_snxsch_1_18() {
    for list in ["1,10", "A6, B6", "D4,D5,D6,E6,F5,F6", "1,2,SCREW"] {
        let text = SnxSchematic::new(sheet_with(body(&["3", list])))
            .write_string()
            .unwrap();
        assert!(
            starts_with_token(&text, SNXSCH_FORMAT_PIN_PAD_LISTS),
            "{list}: {text}"
        );
        let back = SnxSchematic::parse(&text).unwrap();
        assert!(!back.is_from_newer_minor(), "1.18 is this build's own");
        assert!(!back.sheet.is_read_only());
        let lib = back.sheet.lib_symbols.values().next().unwrap();
        assert_eq!(lib.pins[1].pin.number, list);
        assert_eq!(back.write_string().unwrap(), text, "{list}: byte for byte");
    }
}

/// A sheet whose pins each stand for one pad keeps its token and bytes.
#[test]
fn a_sheet_without_a_pad_list_keeps_its_token_and_bytes() {
    let text = SnxSchematic::new(sheet_with(body(&["1", "2", "1,"])))
        .write_string()
        .unwrap();
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    let back = SnxSchematic::parse(&text).unwrap();
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");
}

/// The token follows content: the last list renumbered to one pad goes back
/// to the lower token.
#[test]
fn the_pad_list_decides_the_embedded_token_and_its_removal_lowers_it() {
    let sheet = sheet_with(body(&["1,10"]));
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_PIN_PAD_LISTS);
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, false),
        SNXSCH_FORMAT_PIN_PAD_LISTS
    );
    let mut back = sheet;
    back.lib_symbols = sheet_with(body(&["1"])).lib_symbols;
    assert_eq!(snxsch_token(&back), SNXSCH_FORMAT_V1);
}

/// A refs-only save puts the bodies in the project's table (`snxprj/1.10`),
/// so the sheet itself never says 1.18.
#[test]
fn a_refs_only_save_does_not_write_1_18() {
    let sheet = sheet_with(body(&["1,10"]));
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
}

/// A build that reads up to 1.17 would netlist the list as one pad, so it
/// must see 1.18 as a newer minor: it opens the sheet and refuses to save it.
#[test]
fn a_build_before_1_18_opens_a_pad_list_read_only() {
    let readable = SNXSCH_VERSION.readable;
    let note_style = (readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_NOTE_STYLE)
        .unwrap();
    let before = FormatVersion {
        current: SNXSCH_FORMAT_NOTE_STYLE,
        readable: &readable[..=note_style],
        ..SNXSCH_VERSION
    };
    assert!(!before.readable.contains(&SNXSCH_FORMAT_PIN_PAD_LISTS));
    assert!(before.is_newer_minor(SNXSCH_FORMAT_PIN_PAD_LISTS));
    assert!(before.read(Some(SNXSCH_FORMAT_PIN_PAD_LISTS)).is_ok());
    assert!(before.refuse_save(SNXSCH_FORMAT_PIN_PAD_LISTS).is_err());
}
