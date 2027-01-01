//! A text note's own colours and author (#4368): the keys are written only
//! while set, round-trip byte for byte, and write `snxsch/1.17`; a sheet
//! whose notes set none saves as it did before.

use super::tests::empty_sheet;
use super::*;
use crate::project::ProjectLibSymbols;
use crate::schematic::{
    HAlign, LibSymbol, Point, RichNoteLayout, SchematicSheet, Symbol, TextNote, TextNoteFormat,
    VAlign,
};
use crate::theme::Color;

fn note(n: u128) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(n),
        text: "check the pull-up".into(),
        position: Point::new(3.0, 4.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: TextNoteFormat::Plain,
        rich: RichNoteLayout::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn styled(n: u128) -> TextNote {
    TextNote {
        fill: Some(Color::new(0xff, 0xee, 0x99, 0xff)),
        border_color: Some(Color::new(0x12, 0x34, 0x56, 0x78)),
        text_color: Some(Color::new(0x00, 0x66, 0x00, 0xff)),
        author: Some("A. Writer".into()),
        ..note(n)
    }
}

fn sheet_of(notes: Vec<TextNote>) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.text_notes = notes;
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
fn a_sheet_whose_notes_set_no_style_keeps_its_token_and_bytes() {
    let text = save(&sheet_of(vec![note(1), note(2)]));
    // Other tables may use these words too, so compare with a sheet with no note.
    let without = save(&sheet_of(Vec::new()));
    for key in ["fill", "border_color", "text_color", "author"] {
        assert_eq!(
            text.matches(key).count(),
            without.matches(key).count(),
            "{key}"
        );
    }
    assert!(
        !starts_with_token(&text, SNXSCH_FORMAT_NOTE_STYLE),
        "{text}"
    );
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

#[test]
fn a_styled_note_round_trips_byte_identical_under_the_note_style_token() {
    let sheet = sheet_of(vec![styled(1), note(2)]);
    let text = save(&sheet);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_NOTE_STYLE), "{text}");
    assert!(text.contains("#12345678"), "{text}");
    let back = load(&text);
    assert_eq!(back.text_notes, sheet.text_notes);
    assert_eq!(save(&back), text, "a second save is byte-identical");
}

#[test]
fn any_one_style_field_picks_the_note_style_token() {
    let one_each = [
        TextNote {
            fill: Some(Color::new(1, 2, 3, 255)),
            ..note(1)
        },
        TextNote {
            border_color: Some(Color::new(1, 2, 3, 255)),
            ..note(1)
        },
        TextNote {
            text_color: Some(Color::new(1, 2, 3, 255)),
            ..note(1)
        },
        TextNote {
            author: Some("A. Writer".into()),
            ..note(1)
        },
    ];
    for one in one_each {
        let sheet = sheet_of(vec![one.clone()]);
        assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_NOTE_STYLE);
        assert_eq!(load(&save(&sheet)).text_notes, [one]);
    }
}

#[test]
fn clearing_the_last_note_style_lowers_the_token() {
    let mut sheet = sheet_of(vec![styled(1)]);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_NOTE_STYLE);
    sheet.text_notes[0] = note(1);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
}

/// A build that reads up to 1.14 drops the keys of a typed note on save, so
/// it must see this token as a newer minor.
#[test]
fn a_1_14_build_opens_a_styled_note_read_only() {
    let older = FormatVersion {
        current: SNXSCH_FORMAT_FIELD_TEXTS,
        readable: &["snxsch/1", SNXSCH_FORMAT_V1, SNXSCH_FORMAT_FIELD_TEXTS],
        ..SNXSCH_VERSION
    };
    assert!(older.is_newer_minor(SNXSCH_FORMAT_NOTE_STYLE));
    assert!(older.refuse_save(SNXSCH_FORMAT_NOTE_STYLE).is_err());
    assert!(!SNXSCH_VERSION.is_newer_minor(SNXSCH_FORMAT_NOTE_STYLE));
}

/// A blank author is kept byte for byte but is no style: a sheet whose only
/// "style" is one keeps the lower token.
#[test]
fn a_blank_author_round_trips_without_forcing_the_note_style_token() {
    let blank = TextNote {
        author: Some(String::new()),
        ..note(1)
    };
    assert!(!blank.has_own_style());
    let sheet = sheet_of(vec![blank.clone()]);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
    let text = save(&sheet);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert!(text.contains("author = \"\""), "{text}");
    let back = load(&text);
    assert_eq!(back.text_notes, [blank]);
    assert_eq!(save(&back), text, "a second save is byte-identical");
    let spaces = TextNote {
        author: Some("  ".into()),
        ..note(1)
    };
    assert!(!spaces.has_own_style());
}

/// A project sheet holding `notes` and one part whose body the project
/// table holds.
fn project_sheet(notes: Vec<TextNote>) -> (SchematicSheet, ProjectLibSymbols, String) {
    let body: LibSymbol = serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "description": "1",
        "pin_name_offset": 0.5,
    }))
    .unwrap();
    let mut sheet = sheet_of(notes);
    let key = sheet.embed_body(body).unwrap();
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(0x4368),
        reference: "R1".into(),
        lib_id: "L:A".into(),
        body_ref: key.clone(),
        ..Default::default()
    });
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("A.snxsch", &sheet)]).unwrap();
    (sheet, table, key)
}

fn save_refs_only(sheet: &SchematicSheet, table: &ProjectLibSymbols) -> String {
    let storage = BodyStorage::Project {
        table,
        project_file: "Proj.snxprj",
    };
    SnxSchematic::new(sheet.clone())
        .write_string_as(storage)
        .unwrap()
}

/// A project sheet with a styled note writes 1.17 with refs only, names its
/// body holder and reads back waiting for its bodies, as a 1.14 sheet does.
#[test]
fn a_project_sheet_with_a_styled_note_writes_1_17_with_refs_only() {
    let (sheet, table, key) = project_sheet(vec![styled(1), note(2)]);
    let text = save_refs_only(&sheet, &table);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_NOTE_STYLE), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.17 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.text_notes, sheet.text_notes);
    assert_eq!(
        read.write_string().unwrap(),
        text,
        "a second save, unhydrated, is byte-identical"
    );
}

/// A refs-only sheet whose notes set no style keeps the token it wrote
/// before the note colours existed.
#[test]
fn an_unstyled_refs_only_sheet_keeps_its_old_token() {
    let (sheet, table, _) = project_sheet(vec![note(1), note(2)]);
    let text = save_refs_only(&sheet, &table);
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_PROJECT_BODIES),
        "{text}"
    );
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}

#[test]
fn an_unreadable_note_colour_refuses_the_file_and_names_the_value() {
    let good = save(&sheet_of(vec![styled(1)]));
    let bad = good.replace("#12345678", "#nothex");
    assert_ne!(bad, good);
    let error = SnxSchematic::parse(&bad).expect_err("nothing may be dropped silently");
    assert!(error.to_string().contains("#nothex"), "{error}");
}
