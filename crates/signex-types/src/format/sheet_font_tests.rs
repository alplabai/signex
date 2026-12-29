//! Sheet symbol and sheet entry fonts (#4400): a name, file name or entry
//! with a font writes `snxsch/1.19` and the `sheet_name_fonts`,
//! `sheet_file_fonts` and `sheet_entry_fonts` tables of `[extras.sheet]`; a
//! sheet with none saves as it did before, byte for byte.

use super::tests::{empty_sheet, sample_symbol};
use super::*;
use crate::project::ProjectLibSymbols;
use crate::schematic::{
    ChildSheet, FillType, LibSymbol, Point, SchematicSheet, SheetPin, SheetTextFont, TextStyle,
};

fn child() -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(0x4400_0001),
        name: "Power".into(),
        filename: "power.snxsch".into(),
        position: Point::new(20.0, 20.0),
        size: (30.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: Uuid::from_u128(0x4400_0002),
            name: "VIN".into(),
            direction: "input".into(),
            position: Point::new(20.0, 25.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: SheetTextFont::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: SheetTextFont::default(),
        filename_font: SheetTextFont::default(),
    }
}

fn plain_sheet() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.child_sheets = vec![child()];
    sheet
}

fn font(family: &str) -> SheetTextFont {
    SheetTextFont {
        family: Some(family.into()),
        size: Some(2.54),
        style: TextStyle {
            bold: true,
            italic: true,
        },
    }
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

#[test]
fn a_sheet_without_fonts_writes_no_table_and_keeps_its_token() {
    let text = save(&plain_sheet());
    for key in [
        "sheet_name_fonts",
        "sheet_file_fonts",
        "sheet_entry_fonts",
        "name_font",
        "filename_font",
    ] {
        assert!(!text.contains(key), "{key}: {text}");
    }
    assert!(
        text.starts_with(&format!("format = \"{SNXSCH_FORMAT_V1}\"")),
        "{text}"
    );
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

/// Sets one of a sheet symbol's fonts.
type FontSetter = fn(&mut ChildSheet, SheetTextFont);

#[test]
fn each_font_round_trips_and_only_a_set_one_raises_the_token() {
    let setters: [(&str, FontSetter); 3] = [
        ("sheet_name_fonts", |c, f| c.name_font = f),
        ("sheet_file_fonts", |c, f| c.filename_font = f),
        ("sheet_entry_fonts", |c, f| c.pins[0].font = f),
    ];
    for (table, set) in setters {
        let mut sheet = plain_sheet();
        set(&mut sheet.child_sheets[0], font("Roboto"));
        let text = save(&sheet);
        assert!(
            text.starts_with(&format!("format = \"{SNXSCH_FORMAT_SHEET_FONTS}\"")),
            "{table}: {text}"
        );
        assert!(text.contains(table), "{table}: {text}");
        let again = load(&text);
        assert_eq!(again.child_sheets, sheet.child_sheets, "{table}");
        assert_eq!(save(&again), text, "{table}");

        set(&mut sheet.child_sheets[0], SheetTextFont::default());
        assert_eq!(save(&sheet), save(&plain_sheet()), "{table}");
    }
}

/// One field alone is kept too.
#[test]
fn a_size_alone_round_trips() {
    let mut sheet = plain_sheet();
    sheet.child_sheets[0].name_font.size = Some(3.0);
    let again = load(&save(&sheet));
    assert_eq!(again.child_sheets, sheet.child_sheets);
}

/// An entry of a table naming no symbol or pin is ignored and gone after the
/// next save.
#[test]
fn a_font_of_a_gone_uuid_is_ignored() {
    let mut sheet = plain_sheet();
    sheet.child_sheets[0].name_font = font("Roboto");
    let text = save(&sheet);
    let gone = Uuid::from_u128(0xdead);
    let kept = sheet.child_sheets[0].uuid;
    let ghost = text.replace(
        &format!("sheet_name_fonts.{kept}"),
        &format!("sheet_name_fonts.{gone}"),
    );
    assert_ne!(ghost, text, "the table is keyed by uuid: {text}");
    let read = load(&ghost);
    assert!(read.child_sheets[0].name_font.is_default());
    assert!(!save(&read).contains(&gone.to_string()));
}

/// A size a file supplies that no sheet uses is repaired on load: above the
/// text limit it is capped, a zero or negative size is dropped so the text
/// keeps its default size; one repair each, real sizes kept. A `nan` or
/// `inf` refuses the file, as anywhere in a sheet.
#[test]
fn an_absurd_sheet_text_size_is_repaired_on_load() {
    // A file a save of this build could not write: the sizes are put into
    // the text by hand, as a hostile or corrupt file would carry them.
    let mut sheet = plain_sheet();
    let child = &mut sheet.child_sheets[0];
    child.name_font.size = Some(7.75);
    child.filename_font.size = Some(7.75);
    child.pins[0].font.size = Some(7.75);
    let text = save(&sheet);
    assert_eq!(text.matches("7.75").count(), 3, "{text}");
    let cases = [
        ("2.5", Some(2.5), 0),
        ("1e5", Some(MAX_TEXT_SIZE_MM), 3),
        ("-1.0", None, 3),
        ("0.0", None, 3),
    ];
    // A `nan` or `inf` anywhere in a sheet refuses the whole file at load,
    // naming the key (#924), before any repair can run.
    for cell in ["inf", "nan"] {
        match SnxSchematic::parse(&text.replace("7.75", cell)) {
            Err(FormatError::NonFiniteNumber { path }) => {
                assert!(path.starts_with("extras.sheet.sheet_"), "{cell}: {path}");
                assert!(path.ends_with(".size"), "{cell}: {path}");
            }
            other => panic!("{cell}: expected NonFiniteNumber, got {other:?}"),
        }
    }
    for (cell, want, repairs) in cases {
        let mut read = load(&text.replace("7.75", cell));
        let child = &read.child_sheets[0];
        let sizes = [
            child.name_font.size,
            child.filename_font.size,
            child.pins[0].font.size,
        ];
        assert_eq!(sizes, [want; 3], "{cell}");
        assert_eq!(read.take_load_repairs().len(), repairs, "{cell}");
    }
}

/// A project sheet with a sheet symbol font writes 1.19 with refs only,
/// names its body holder and reads back waiting for its bodies, as a 1.18
/// sheet does.
#[test]
fn a_project_sheet_with_a_sheet_font_writes_1_19_with_refs_only() {
    let body: LibSymbol = serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "description": "1",
        "pin_name_offset": 0.5,
    }))
    .unwrap();
    let mut sheet = plain_sheet();
    let key = sheet.embed_body(body).unwrap();
    let mut symbol = sample_symbol();
    symbol.lib_id = "L:A".into();
    symbol.body_ref = key;
    sheet.symbols.push(symbol);
    sheet.child_sheets[0].name_font = font("Roboto");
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
        text.starts_with(&format!("format = \"{SNXSCH_FORMAT_SHEET_FONTS}\"")),
        "{text}"
    );
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.19 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.child_sheets, sheet.child_sheets);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}

/// A sheet with a sheet symbol font is this build's own minor, and a build
/// that reads up to 1.18 opens it read-only.
#[test]
fn a_sheet_font_sheet_is_this_builds_own_minor_and_read_only_before() {
    assert!(SNXSCH_VERSION.readable.contains(&SNXSCH_FORMAT_SHEET_FONTS));
    let mut sheet = plain_sheet();
    sheet.child_sheets[0].pins[0].font = font("Roboto");
    let file = SnxSchematic::parse(&save(&sheet)).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
    // A build that reads up to 1.18, whatever came after 1.19.
    let at = (SNXSCH_VERSION.readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_SHEET_FONTS)
        .unwrap();
    let older = FormatVersion {
        current: SNXSCH_FORMAT_TEXT_STYLE,
        readable: &SNXSCH_VERSION.readable[..at],
        ..SNXSCH_VERSION
    };
    assert!(!older.readable.contains(&SNXSCH_FORMAT_SHEET_FONTS));
    assert!(older.is_newer_minor(SNXSCH_FORMAT_SHEET_FONTS));
    assert!(older.refuse_save(SNXSCH_FORMAT_SHEET_FONTS).is_err());
}
