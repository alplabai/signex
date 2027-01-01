//! Bold and italic schematic texts (#4394): a designator, value, parameter
//! text, net label or text note that is not plain writes `snxsch/1.18`
//! (`ref_style` / `val_style` in the part's table, `note_styles` in
//! `[extras.sheet]`, the label `text_style` column); a sheet whose texts are
//! all plain saves as it did before, byte for byte. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use super::tests::empty_sheet;
use super::*;
use crate::project::ProjectLibSymbols;
use crate::schematic::{
    HAlign, Label, LabelType, LibSymbol, Point, SchematicSheet, Symbol, SymbolFieldText, TextNote,
    TextProp, TextStyle, VAlign,
};

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};
const ITALIC: TextStyle = TextStyle {
    bold: false,
    italic: true,
};
const BOTH: TextStyle = TextStyle {
    bold: true,
    italic: true,
};

fn prop(x: f64, y: f64) -> TextProp {
    TextProp {
        position: Point::new(x, y),
        rotation: 0.0,
        font_size: 1.27,
        font_family: Some("Inter".into()),
        style: TextStyle::default(),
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
    symbol
}

fn note(n: u128) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(n),
        text: "Keep the loop small".into(),
        position: Point::new(40.0, 40.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: Some("Inter".into()),
        style: TextStyle::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn label(n: u128, text: &str) -> Label {
    Label::with_id(
        Uuid::from_u128(n),
        text.to_string(),
        Point::new(20.0, 5.0 * n as f64),
        LabelType::Net,
    )
}

/// Two parts, two labels and a note, every text plain.
fn plain_sheet() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.symbols = vec![part(1), part(2)];
    sheet.labels = vec![label(3, "SDA"), label(4, "SCL")];
    sheet.text_notes = vec![note(5)];
    sheet
}

/// The plain sheet with one text of every kind styled.
fn styled_sheet() -> SchematicSheet {
    let mut sheet = plain_sheet();
    let part = &mut sheet.symbols[0];
    part.ref_text.as_mut().unwrap().style = BOLD;
    part.val_text.as_mut().unwrap().style = ITALIC;
    let mut tolerance = part.new_field_text("Tolerance", Uuid::from_u128(0x4394));
    tolerance.text.style = BOTH;
    part.field_texts.push(tolerance);
    sheet.labels[0].style = BOTH;
    sheet.text_notes[0].style = ITALIC;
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
fn a_plain_sheet_writes_no_style_and_keeps_its_token() {
    let text = save(&plain_sheet());
    for key in [
        "ref_style",
        "val_style",
        "note_styles",
        "text_style",
        "bold",
        "italic",
    ] {
        assert!(!text.contains(key), "{key}: {text}");
    }
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

#[test]
fn every_styled_kind_round_trips_on_1_18() {
    let sheet = styled_sheet();
    let text = save(&sheet);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_TEXT_STYLE), "{text}");
    for key in ["ref_style", "val_style", "note_styles", "text_style"] {
        assert!(text.contains(key), "{key}: {text}");
    }
    let back = load(&text);
    let (part, plain) = (&back.symbols[0], &back.symbols[1]);
    assert_eq!(part.ref_text.as_ref().unwrap().style, BOLD);
    assert_eq!(part.val_text.as_ref().unwrap().style, ITALIC);
    assert_eq!(part.field_texts[0].text.style, BOTH);
    assert_eq!(plain.ref_text.as_ref().unwrap().style, TextStyle::default());
    assert_eq!(back.labels[0].style, BOTH);
    assert_eq!(back.labels[1].style, TextStyle::default(), "a plain row");
    assert_eq!(back.text_notes[0].style, ITALIC);
    assert_eq!(save(&back), text, "a second save is byte-identical");
}

/// The families stay where they were: a style does not move them.
#[test]
fn a_style_keeps_the_family_beside_it() {
    let back = load(&save(&styled_sheet()));
    let part = &back.symbols[0];
    assert_eq!(
        part.ref_text.as_ref().unwrap().font_family.as_deref(),
        Some("Inter")
    );
    assert_eq!(back.text_notes[0].font_family.as_deref(), Some("Inter"));
}

/// Styling a text and setting it plain again gives back the same bytes,
/// lower token included.
#[test]
fn styling_then_clearing_saves_byte_for_byte_as_before() {
    let before = save(&plain_sheet());
    let set: [fn(&mut SchematicSheet, TextStyle); 4] = [
        |s, style| s.symbols[0].ref_text.as_mut().unwrap().style = style,
        |s, style| s.symbols[1].val_text.as_mut().unwrap().style = style,
        |s, style| s.labels[1].style = style,
        |s, style| s.text_notes[0].style = style,
    ];
    for (n, set) in set.into_iter().enumerate() {
        let mut sheet = plain_sheet();
        set(&mut sheet, BOLD);
        assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_TEXT_STYLE, "kind {n}");
        assert_ne!(save(&sheet), before, "kind {n}");
        set(&mut sheet, TextStyle::default());
        assert_eq!(save(&sheet), before, "kind {n}");
    }
}

/// A label `text_style` cell with a word this build does not know loads as
/// a plain label and is written back as it was read. A cell with a space is
/// written quoted, and the table's columns are aligned with spaces, so the
/// cell is matched by its quoted words alone.
#[test]
fn an_unknown_label_style_word_is_kept() {
    let saved = save(&styled_sheet());
    let (known, unknown) = ("\"bold italic\"", "\"bold wavy\"");
    assert_eq!(
        saved.matches(known).count(),
        1,
        "one styled label cell: {saved}"
    );
    let text = saved.replace(known, unknown);
    let back = load(&text);
    assert_eq!(back.labels[0].style, TextStyle::default());
    assert!(save(&back).contains(unknown), "the cell is kept");
}

/// A build that reads up to 1.17 opens a 1.18 sheet read-only; this build
/// reads and edits it.
#[test]
fn a_styled_sheet_is_this_builds_own_minor_and_read_only_before() {
    assert!(SNXSCH_VERSION.readable.contains(&SNXSCH_FORMAT_TEXT_STYLE));
    let file = SnxSchematic::parse(&save(&styled_sheet())).unwrap();
    assert!(!file.is_from_newer_minor());
    assert!(!file.sheet.is_read_only());
    // A build that reads up to the token before 1.18, whatever came after.
    let at = (SNXSCH_VERSION.readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_TEXT_STYLE)
        .unwrap();
    let older = FormatVersion {
        current: SNXSCH_FORMAT_NOTE_STYLE,
        readable: &SNXSCH_VERSION.readable[..at],
        ..SNXSCH_VERSION
    };
    assert!(!older.readable.contains(&SNXSCH_FORMAT_TEXT_STYLE));
    assert!(older.is_newer_minor(SNXSCH_FORMAT_TEXT_STYLE));
    assert!(older.refuse_save(SNXSCH_FORMAT_TEXT_STYLE).is_err());
}

/// A project sheet with a styled text writes 1.18 with refs only, names its
/// body holder and reads back waiting for its bodies, as a 1.6 sheet does.
#[test]
fn a_project_sheet_with_a_style_writes_1_18_with_refs_only() {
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
    symbol.ref_text.as_mut().unwrap().style = BOLD;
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
    assert!(starts_with_token(&text, SNXSCH_FORMAT_TEXT_STYLE), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.18 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.symbols[0].ref_text, sheet.symbols[0].ref_text);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}

/// #4403 review: a sheet with a coloured note (1.17) and a bold text writes
/// the text-style token on both save paths, embedding and refs-only, so a
/// build that knows 1.17 but not the style opens it read-only.
#[test]
fn a_coloured_note_and_a_bold_text_write_the_style_token_on_both_paths() {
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
    symbol.body_ref = key;
    sheet.symbols.push(symbol);
    let mut coloured = note(5);
    coloured.fill = Some(crate::theme::Color::new(240, 240, 240, 255));
    sheet.text_notes.push(coloured);
    let mut bold = label(3, "SDA");
    bold.style = BOLD;
    sheet.labels.push(bold);
    let embedded = save(&sheet);
    assert!(
        starts_with_token(&embedded, SNXSCH_FORMAT_TEXT_STYLE),
        "{embedded}"
    );
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("A.snxsch", &sheet)]).unwrap();
    let refs_only = SnxSchematic::new(sheet.clone())
        .write_string_as(BodyStorage::Project {
            table: &table,
            project_file: "Proj.snxprj",
        })
        .unwrap();
    assert!(
        starts_with_token(&refs_only, SNXSCH_FORMAT_TEXT_STYLE),
        "{refs_only}"
    );
    sheet.labels[0].style = TextStyle::default();
    assert!(starts_with_token(&save(&sheet), SNXSCH_FORMAT_NOTE_STYLE));
}

/// A parameter text started like the part's value text takes its style too.
#[test]
fn a_new_parameter_text_takes_the_value_texts_style() {
    let mut symbol = part(1);
    symbol.val_text.as_mut().unwrap().style = ITALIC;
    let text: SymbolFieldText = symbol.new_field_text("Tolerance", Uuid::from_u128(7));
    let like = symbol.val_text.as_ref().unwrap();
    assert_eq!(text.text.font_family, like.font_family);
    assert_eq!(text.text.style, like.style);
}

#[test]
fn a_style_cell_names_each_style_and_refuses_an_unknown_word() {
    for style in [TextStyle::default(), BOLD, ITALIC, BOTH] {
        assert_eq!(TextStyle::from_cell(style.cell()), Some(style), "{style:?}");
    }
    assert_eq!(TextStyle::from_cell("italic  bold"), Some(BOTH));
    assert_eq!(TextStyle::from_cell("heavy"), None);
}
