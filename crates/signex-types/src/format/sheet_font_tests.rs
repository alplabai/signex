//! Sheet symbol and sheet entry fonts (#4400): a name, file name or entry
//! with a font writes `snxsch/1.16` and the `sheet_name_fonts`,
//! `sheet_file_fonts` and `sheet_entry_fonts` tables of `[extras.sheet]`; a
//! sheet with none saves as it did before, byte for byte.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{
    ChildSheet, FillType, Point, SchematicSheet, SheetPin, SheetTextFont, TextStyle,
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

#[test]
fn each_font_round_trips_and_only_a_set_one_raises_the_token() {
    let setters: [(&str, fn(&mut ChildSheet, SheetTextFont)); 3] = [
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
