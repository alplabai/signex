//! A device sheet symbol's library link (#3511): `library_sheet` on a
//! sheet symbol in `[extras.sheet] child_sheets`, written only when set, and
//! `snxsch/1.13` only while a sheet symbol has one.

use super::tests::empty_sheet;
use super::*;
use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
use crate::project::ProjectLibSymbols;
use crate::schematic::{
    Bus, ChildSheet, FillType, LibSymbol, LibrarySheetLink, NetParameter, Point, SchDrawing,
    SchTimingDiagram, SchematicSheet, Symbol,
};

/// The uuid the link names; written as this text in the file.
const DEVICE_SHEET_UUID: u128 = 0x77;
const DEVICE_SHEET_UUID_TEXT: &str = "00000000-0000-0000-0000-000000000077";

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn link() -> LibrarySheetLink {
    LibrarySheetLink {
        library: "Power Parts".to_string(),
        path: "devices/buck/buck \"3A\".snxsch".to_string(),
        sheet_uuid: Uuid::from_u128(DEVICE_SHEET_UUID),
    }
}

fn parameters(name: &str, value: &str) -> Vec<NetParameter> {
    vec![NetParameter {
        name: name.to_string(),
        value: value.to_string(),
    }]
}

fn body() -> LibSymbol {
    serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "description": "1",
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol")
}

fn sheet_symbol(n: u128, name: &str, library_sheet: Option<LibrarySheetLink>) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(n),
        name: name.to_string(),
        filename: format!("{name}.snxsch"),
        position: Point::new(25.4, 25.4),
        size: (30.48, 20.32),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

/// A sheet with a device sheet symbol and a plain one.
fn sheet_with_link() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.child_sheets = vec![
        sheet_symbol(1, "Buck", Some(link())),
        sheet_symbol(2, "Logic", None),
    ];
    sheet
}

/// The sheet of [`sheet_with_link`] with no link.
fn sheet_without_link() -> SchematicSheet {
    let mut sheet = sheet_with_link();
    sheet.child_sheets[0].library_sheet = None;
    sheet
}

#[test]
fn a_device_sheet_link_round_trips_under_1_13() {
    let sheet = sheet_with_link();
    let text = save(&sheet);
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_DEVICE_SHEETS),
        "{text}"
    );
    assert!(text.contains(DEVICE_SHEET_UUID_TEXT), "{text}");
    let again = load(&text);
    assert_eq!(again.child_sheets, sheet.child_sheets);
    assert_eq!(again.child_sheets[0].library_sheet, Some(link()));
    assert_eq!(again.child_sheets[1].library_sheet, None);
    assert_eq!(save(&again), text, "a second save is byte-identical");
}

/// A sheet whose sheet symbols have no link writes the token its other
/// content needs and no key, byte for byte; removing the last link goes
/// back to that token.
#[test]
fn a_sheet_without_a_link_keeps_its_token_and_bytes() {
    let plain = sheet_without_link();
    let text = save(&plain);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert!(!text.contains("library_sheet"), "{text}");
    assert_eq!(snxsch_token(&plain), SNXSCH_FORMAT_V1);
    assert_eq!(save(&load(&text)), text, "re-saved unchanged");

    let mut unlinked = sheet_with_link();
    unlinked.child_sheets[0].library_sheet = None;
    assert_eq!(save(&unlinked), text, "removed: the old bytes");
}

/// A link wins over every lower rule, on both token paths.
#[test]
fn a_link_raises_the_token_to_1_13_on_both_paths() {
    let mut sheet = sheet_with_link();
    sheet.buses.push(Bus {
        uuid: Uuid::from_u128(9),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        stroke_width: 0.4,
        color: None,
    });
    sheet
        .net_parameters
        .insert("+3V3".to_string(), parameters("Voltage", "3.3 V"));
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_DEVICE_SHEETS);
    for refs_only in [false, true] {
        assert_eq!(
            sch_token::snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_DEVICE_SHEETS,
            "refs_only {refs_only}"
        );
    }
    sheet.child_sheets[0].library_sheet = None;
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_NET_PARAMETERS);
    sheet.net_parameters.clear();
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_BUS_STYLE);
    assert_eq!(
        sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
}

/// A build whose policy stops at 1.11 sees 1.13 as a newer minor: it opens
/// the sheet read-only and refuses its saves, so it never drops the link.
#[test]
fn a_1_11_build_opens_1_13_read_only() {
    let older = FormatVersion {
        current: SNXSCH_FORMAT_NET_PARAMETERS,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            SNXSCH_FORMAT_NO_ERC_RULES,
            SNXSCH_FORMAT_REFINEMENT,
            SNXSCH_FORMAT_BUS_STYLE,
            SNXSCH_FORMAT_CURVES,
            SNXSCH_FORMAT_PROJECT_BODIES,
            SNXSCH_FORMAT_EXPLICIT_NO_FILL,
            SNXSCH_FORMAT_BLANKET_POURS,
            SNXSCH_FORMAT_PIN_INSIDE_MARKS,
            SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
            SNXSCH_FORMAT_NET_PARAMETERS,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::Refused,
    };
    let token = SNXSCH_FORMAT_DEVICE_SHEETS;
    assert_eq!(older.read(Some(token)).unwrap(), token);
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(token).is_err());
    assert!(!SNXSCH_VERSION.is_newer_minor(token));
    assert!(SNXSCH_VERSION.read(Some(token)).is_ok());
}

/// The token a file written by this build carries opens for editing here.
#[test]
fn a_1_13_sheet_opens_for_editing() {
    let read = SnxSchematic::parse(&save(&sheet_with_link())).unwrap();
    assert!(!read.is_from_newer_minor());
    assert!(!read.sheet.is_read_only());
}

/// 1.12 (timing diagrams, #3522) sits below 1.13 and is this build's own
/// token: a 1.12 file opens for editing. Until 1.12 landed it was reserved
/// and refused by name.
#[test]
fn a_1_12_sheet_opens_for_editing() {
    assert!(
        SNXSCH_VERSION
            .readable
            .contains(&SNXSCH_FORMAT_TIMING_DIAGRAMS)
    );
    let read = SnxSchematic::parse(&save(&with_timing_diagram(empty_sheet()))).unwrap();
    assert!(starts_with_token(
        &save(&read.sheet),
        SNXSCH_FORMAT_TIMING_DIAGRAMS
    ));
    assert!(!read.is_from_newer_minor());
    assert!(!read.sheet.is_read_only());
}

fn with_timing_diagram(mut sheet: SchematicSheet) -> SchematicSheet {
    let diagram = SchTimingDiagram::new(
        Uuid::from_u128(0x7d),
        Point::new(25.4, 50.8),
        "{ signal: [ { name: \"clk\", wave: \"p...\" } ] }".to_string(),
        [61.5, 22.75],
    );
    sheet.drawings.push(SchDrawing::TimingDiagram(diagram));
    sheet
}

/// 1.13 is 1.12 plus device sheet links: a sheet with a link and a timing
/// diagram writes 1.13 on both token paths, keeps both, and writes 1.12 again
/// once the link is gone.
#[test]
fn a_link_and_a_timing_diagram_write_1_13() {
    let mut sheet = with_timing_diagram(sheet_with_link());
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_DEVICE_SHEETS);
    for refs_only in [false, true] {
        assert_eq!(
            sch_token::snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_DEVICE_SHEETS,
            "refs_only {refs_only}"
        );
    }
    let again = load(&save(&sheet));
    assert_eq!(again.drawings, sheet.drawings);
    assert_eq!(again.child_sheets, sheet.child_sheets);
    sheet.child_sheets[0].library_sheet = None;
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_TIMING_DIAGRAMS);
    for refs_only in [false, true] {
        assert_eq!(
            sch_token::snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_TIMING_DIAGRAMS,
            "refs_only {refs_only}"
        );
    }
}

/// Other sheet extras and the unlinked sheet symbol are not disturbed.
#[test]
fn a_link_does_not_disturb_other_sheet_extras() {
    let mut sheet = sheet_with_link();
    sheet.title_block.insert("title".into(), "T".into());
    sheet
        .net_parameters
        .insert("CLK".to_string(), parameters("Impedance", "50"));
    let again = load(&save(&sheet));
    assert_eq!(again.title_block, sheet.title_block);
    assert_eq!(again.net_parameters, sheet.net_parameters);
    assert_eq!(again.child_sheets, sheet.child_sheets);
}

/// A project sheet with a link writes 1.13 with refs only, names its body
/// holder and reads back waiting for its bodies, as a 1.6 sheet does.
#[test]
fn a_project_sheet_with_a_link_writes_1_13_with_refs_only() {
    let mut sheet = sheet_with_link();
    let key = sheet.embed_body(body()).unwrap();
    sheet.symbols.push(Symbol {
        uuid: Uuid::from_u128(0x30),
        lib_id: "L:A".into(),
        body_ref: key.clone(),
        reference: "U1".into(),
        ..Default::default()
    });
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
        starts_with_token(&text, SNXSCH_FORMAT_DEVICE_SHEETS),
        "{text}"
    );
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.13 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.child_sheets, sheet.child_sheets);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}

/// A sheet symbol is plain serde, as every other `child_sheets` field: a
/// link missing a field, or naming a bad uuid, refuses the whole sheet with
/// a load error at the bad line, never a silently dropped link.
#[test]
fn a_malformed_link_is_a_load_error() {
    let text = save(&sheet_with_link());

    let missing = text.replace("sheet_uuid =", "sheet_uuid_unknown =");
    let err = SnxSchematic::parse(&missing).unwrap_err();
    assert!(err.to_string().contains("sheet_uuid"), "{err}");

    let bad_uuid = text.replace(DEVICE_SHEET_UUID_TEXT, "not-a-uuid");
    assert_ne!(bad_uuid, text);
    let err = SnxSchematic::parse(&bad_uuid).unwrap_err();
    assert!(err.to_string().contains("not-a-uuid"), "{err}");
}
