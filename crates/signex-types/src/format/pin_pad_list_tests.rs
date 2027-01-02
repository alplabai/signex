//! A pin that lists several pads in an embedded library body (#4424) writes
//! `snxsch/1.22`; a sheet without one keeps its bytes and its lower token; a
//! refs-only save carries no body and so no 1.22; a build that reads up to
//! 1.21 opens it read-only.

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

/// Each list survives a save and a load as written, the file says 1.22 and a
/// second save is byte for byte the first.
#[test]
fn a_pad_list_round_trips_as_written_in_snxsch_1_22() {
    for list in ["1,10", "A6, B6", "D4,D5,D6,E6,F5,F6", "1,2,SCREW"] {
        let text = SnxSchematic::new(sheet_with(body(&["3", list])))
            .write_string()
            .unwrap();
        assert!(
            starts_with_token(&text, SNXSCH_FORMAT_PIN_PAD_LISTS),
            "{list}: {text}"
        );
        let back = SnxSchematic::parse(&text).unwrap();
        assert!(!back.is_from_newer_minor(), "1.22 is this build's own");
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

/// A refs-only save puts the bodies in the project's table (`snxprj/1.11`),
/// so the sheet itself never says 1.22.
#[test]
fn a_refs_only_save_does_not_write_1_22() {
    let sheet = sheet_with(body(&["1,10"]));
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
}

/// A sticky note, content of 1.21, trunk's newest token before pad lists.
fn sticky_note() -> crate::schematic::TextNote {
    use crate::schematic::{HAlign, NoteFrame, RichNoteLayout, TextNote, TextNoteFormat, VAlign};
    TextNote {
        uuid: uuid::Uuid::from_u128(2),
        text: "check the pull-up".into(),
        position: Point::new(3.0, 4.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: TextNoteFormat::Typst,
        rich: RichNoteLayout {
            frame: NoteFrame::Sticky,
            ..RichNoteLayout::default()
        },
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

/// With a 1.21 look on the sheet a pad list still writes 1.22; renumbering
/// the pin to one pad writes 1.21 again, byte for byte the save of the same
/// sheet that never had the list.
#[test]
fn a_pad_list_sits_on_the_newest_token_and_falls_back_to_it() {
    let with_look = |numbers: &[&str]| {
        let mut sheet = sheet_with(body(numbers));
        sheet.text_notes.push(sticky_note());
        sheet
    };
    let save = |sheet: SchematicSheet| SnxSchematic::new(sheet).write_string().unwrap();
    let listed = save(with_look(&["3", "1,10"]));
    assert!(
        starts_with_token(&listed, SNXSCH_FORMAT_PIN_PAD_LISTS),
        "{listed}"
    );

    // The renumbered body is embedded again under its new ref, as an edit
    // of the body does.
    let mut back = SnxSchematic::parse(&listed).unwrap().sheet;
    let old_ref = back.symbols[0].body_ref.clone();
    let mut renumbered = back.lib_symbols.remove(&old_ref).expect("embedded");
    renumbered.pins[1].pin.number = "1".into();
    back.symbols[0].body_ref = back.embed_body(renumbered).unwrap();
    let lowered = save(back);
    assert!(
        starts_with_token(&lowered, SNXSCH_FORMAT_SCH_LOOKS),
        "{lowered}"
    );
    assert_eq!(lowered, save(with_look(&["3", "1"])), "byte for byte");
}

/// A build that reads up to 1.21 would netlist the list as one pad, so it
/// must see 1.22 as a newer minor: it opens the sheet and refuses to save it.
#[test]
fn a_build_before_1_22_opens_a_pad_list_read_only() {
    let readable = SNXSCH_VERSION.readable;
    let sch_looks = (readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_SCH_LOOKS)
        .unwrap();
    let before = FormatVersion {
        current: SNXSCH_FORMAT_SCH_LOOKS,
        readable: &readable[..=sch_looks],
        ..SNXSCH_VERSION
    };
    assert!(!before.readable.contains(&SNXSCH_FORMAT_PIN_PAD_LISTS));
    assert!(before.is_newer_minor(SNXSCH_FORMAT_PIN_PAD_LISTS));
    assert!(before.read(Some(SNXSCH_FORMAT_PIN_PAD_LISTS)).is_ok());
    assert!(before.refuse_save(SNXSCH_FORMAT_PIN_PAD_LISTS).is_err());
}
