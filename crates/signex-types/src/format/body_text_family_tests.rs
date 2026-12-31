//! Body text font family (#4401): a symbol body text with a family writes
//! `snxsch/1.20` on a sheet that embeds the body and `snxprj/1.10` in a
//! project table; a refs-only sheet carries no body and so no 1.20, as with
//! body pictures; without a family both keep their token and bytes.

use super::tests::{empty_sheet, sample_symbol};
use super::*;
use crate::project::{
    ProjectData, ProjectLibSymbols, SNXPRJ_FORMAT_BODY_TEXT_FAMILY, SNXPRJ_FORMAT_SYMBOL_IMAGES,
    SNXPRJ_VERSION, snxprj_opens_read_only, snxprj_token,
};
use crate::schematic::{Graphic, LibGraphic, LibSymbol, Point, SchematicSheet};

fn body(font_family: Option<&str>) -> LibSymbol {
    LibSymbol {
        id: "lib:note".into(),
        reference: "U".into(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: vec![LibGraphic {
            unit: 1,
            body_style: 1,
            graphic: Graphic::Text {
                text: "VREF".into(),
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                font_size: 1.27,
                bold: false,
                italic: false,
                font_family: font_family.map(str::to_owned),
                justify_h: Default::default(),
                justify_v: Default::default(),
            },
            authored_fill: None,
        }],
        pins: Vec::new(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.508,
    }
}

/// A sheet with one part drawn by `body`, embedded under the ref
/// `embed_body` gives it.
fn sheet(font_family: Option<&str>) -> SchematicSheet {
    let mut sheet = empty_sheet();
    let body_ref = sheet.embed_body(body(font_family)).unwrap();
    let mut symbol = sample_symbol();
    symbol.lib_id = "lib:note".into();
    symbol.body_ref = body_ref;
    sheet.symbols.push(symbol);
    sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

#[test]
fn a_body_text_family_writes_1_20_and_round_trips_byte_for_byte() {
    let text = save(&sheet(Some("Roboto")));
    assert!(text.contains("format = \"snxsch/1.20\""), "{text}");
    assert!(text.contains("font_family"), "{text}");
    let back = SnxSchematic::parse(&text).unwrap().sheet;
    // The tables' entries: the table type shares its storage and has no `==`.
    assert_eq!(*back.lib_symbols, *sheet(Some("Roboto")).lib_symbols);
    assert_eq!(save(&back), text);
}

#[test]
fn a_sheet_without_a_family_keeps_its_token_and_writes_no_key() {
    let text = save(&sheet(None));
    assert!(!text.contains("snxsch/1.20"), "{text}");
    assert!(!text.contains("font_family"), "{text}");
    assert_eq!(snxsch_token(&sheet(None)), snxsch_token(&empty_sheet()));
}

/// A refs-only save puts the body, and its family, in the project's table
/// (which writes `snxprj/1.10`), so the sheet itself stays a 1.6 sheet: it
/// names its body holder, reads back waiting for its bodies, and an
/// unhydrated re-save writes it again byte for byte, as with body pictures.
#[test]
fn a_project_sheet_with_a_body_text_family_stays_1_6_with_refs_only() {
    let mut sheet = empty_sheet();
    let key = sheet.embed_body(body(Some("Roboto"))).unwrap();
    let mut symbol = sample_symbol();
    symbol.lib_id = "lib:note".into();
    symbol.body_ref = key;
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
        text.starts_with(&format!("format = \"{SNXSCH_FORMAT_PROJECT_BODIES}\"")),
        "{text}"
    );
    assert!(
        !text.contains("font_family"),
        "the family is the table's: {text}"
    );
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor());
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
    assert!(table.has_text_family(), "the table keeps the family");
}

/// A sheet with a body text family is this build's own minor, and a build
/// that reads up to 1.19 opens it read-only.
#[test]
fn a_body_text_family_sheet_is_this_builds_own_minor_and_read_only_before() {
    assert!(
        SNXSCH_VERSION
            .readable
            .contains(&SNXSCH_FORMAT_BODY_TEXT_FAMILY)
    );
    let file = SnxSchematic::parse(&save(&sheet(Some("Roboto")))).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
    // A build that reads up to 1.19, whatever came after 1.20.
    let at = (SNXSCH_VERSION.readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_BODY_TEXT_FAMILY)
        .unwrap();
    let older = FormatVersion {
        current: SNXSCH_FORMAT_SHEET_FONTS,
        readable: &SNXSCH_VERSION.readable[..at],
        ..SNXSCH_VERSION
    };
    assert!(!older.readable.contains(&SNXSCH_FORMAT_BODY_TEXT_FAMILY));
    assert!(older.is_newer_minor(SNXSCH_FORMAT_BODY_TEXT_FAMILY));
    assert!(older.refuse_save(SNXSCH_FORMAT_BODY_TEXT_FAMILY).is_err());
}

/// A project file with a body text family in its table is this build's own
/// minor, and a build that reads up to 1.9 opens it read-only.
#[test]
fn a_body_text_family_project_is_this_builds_own_minor_and_read_only_before() {
    assert!(
        SNXPRJ_VERSION
            .readable
            .contains(&SNXPRJ_FORMAT_BODY_TEXT_FAMILY)
    );
    assert!(!snxprj_opens_read_only(SNXPRJ_FORMAT_BODY_TEXT_FAMILY));
    assert!(
        SNXPRJ_VERSION
            .refuse_save(SNXPRJ_FORMAT_BODY_TEXT_FAMILY)
            .is_ok()
    );
    // A build that reads up to 1.9, whatever came after 1.10.
    let at = (SNXPRJ_VERSION.readable.iter())
        .position(|token| *token == SNXPRJ_FORMAT_BODY_TEXT_FAMILY)
        .unwrap();
    let older = FormatVersion {
        current: SNXPRJ_FORMAT_SYMBOL_IMAGES,
        readable: &SNXPRJ_VERSION.readable[..at],
        ..SNXPRJ_VERSION
    };
    assert!(!older.readable.contains(&SNXPRJ_FORMAT_BODY_TEXT_FAMILY));
    assert!(older.is_newer_minor(SNXPRJ_FORMAT_BODY_TEXT_FAMILY));
    assert!(older.refuse_save(SNXPRJ_FORMAT_BODY_TEXT_FAMILY).is_err());
}

#[test]
fn the_project_token_follows_the_table_bodies() {
    let mut data: ProjectData = serde_json::from_value(serde_json::json!({
        "name": "P", "dir": "", "schematic_root": null, "pcb_file": null
    }))
    .unwrap();
    let before = snxprj_token(&data);
    data.lib_symbols.adopt(body(None)).unwrap();
    assert_ne!(snxprj_token(&data), SNXPRJ_FORMAT_BODY_TEXT_FAMILY);
    data.lib_symbols.adopt(body(Some("Roboto"))).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_BODY_TEXT_FAMILY);
    data.lib_symbols = Default::default();
    assert_eq!(snxprj_token(&data), before);
}
