//! #3522: placed timing diagrams round-trip as `[[extras.sheet.timing_diagrams]]`
//! rows and write `snxsch/1.12` only while the sheet holds one; builds that
//! read up to 1.10 or 1.11 open such a sheet read-only and keep the rows.

use uuid::Uuid;

use crate::format::sch_token::snxsch_token_for;
use crate::format::tests::empty_sheet;
use crate::format::{
    SNXSCH_FORMAT_BLANKET_POURS, SNXSCH_FORMAT_BUS_STYLE, SNXSCH_FORMAT_CURVES,
    SNXSCH_FORMAT_DIRECTIVE_DISPLAY, SNXSCH_FORMAT_EXPLICIT_NO_FILL, SNXSCH_FORMAT_NET_PARAMETERS,
    SNXSCH_FORMAT_NO_ERC_RULES, SNXSCH_FORMAT_PIN_INSIDE_MARKS, SNXSCH_FORMAT_PROJECT_BODIES,
    SNXSCH_FORMAT_REFINEMENT, SNXSCH_FORMAT_TIMING_DIAGRAMS, SNXSCH_FORMAT_V1, SNXSCH_VERSION,
    SheetLoadRepair, SnxSchematic, snxsch_token,
};
use crate::format_version::FormatVersion;
use crate::schematic::{
    DirectiveDisplay, DrawingPlacement, LaneBinding, NetParameter, Point, SchDirective, SchDrawing,
    SchTimingDiagram, SchematicSheet,
};

const DIAGRAM: &str = "0192a8c0-0012-7000-8000-000000000001";

/// The tokens a build that reads up to 1.10 knows.
const UP_TO_1_10: &[&str] = &[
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
];

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("a format line first")
}

fn diagram() -> SchTimingDiagram {
    let source = "{ signal: [\n  { name: \"clk\", wave: \"p...\" },\n  { name: \"dat\" }\n] }";
    let mut diagram = SchTimingDiagram::new(
        Uuid::parse_str(DIAGRAM).unwrap(),
        Point::new(25.4, 50.8),
        source.to_string(),
        [61.5, 22.75],
    );
    diagram.bindings.push(LaneBinding {
        lane: 1,
        lane_name: "dat".to_string(),
        net: "DATA0".to_string(),
        unknown: Default::default(),
    });
    diagram
}

fn with_diagram(mut sheet: SchematicSheet) -> SchematicSheet {
    sheet.drawings.push(SchDrawing::TimingDiagram(diagram()));
    sheet
}

fn net_parameters(mut sheet: SchematicSheet) -> SchematicSheet {
    sheet.net_parameters.insert(
        "+3V3".to_string(),
        vec![NetParameter {
            name: "Voltage".to_string(),
            value: "3.3 V".to_string(),
        }],
    );
    sheet
}

fn directive_display(mut sheet: SchematicSheet) -> SchematicSheet {
    sheet.directives.push(SchDirective::DiffPair {
        uuid: Uuid::from_u128(0x22),
        position: Point::new(5.08, 5.08),
        class: None,
        display: DirectiveDisplay::Tag,
        color: None,
    });
    sheet
}

#[test]
fn a_sheet_with_a_timing_diagram_writes_1_12() {
    let mut sheet = with_diagram(empty_sheet());
    if let Some(SchDrawing::TimingDiagram(t)) = sheet.drawings.first_mut() {
        t.rotation = 3;
        t.scale_percent = 250;
        t.locked = true;
    }
    let text = save(&sheet);
    assert_eq!(token_of(&text), SNXSCH_FORMAT_TIMING_DIAGRAMS, "{text}");
    assert!(text.contains("[[extras.sheet.timing_diagrams]]"), "{text}");
    assert!(!text.contains("[[extras.sheet.drawings]]"), "{text}");
    assert!(!text.contains("locked_objects"), "{text}");
    let again = load(&text);
    assert_eq!(again.drawings, sheet.drawings);
    assert_eq!(save(&again), text, "a second save is byte-identical");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor());
    assert!(!read.sheet.is_read_only());
}

/// A sheet without a diagram writes the token its other content needs, byte
/// for byte; removing the last diagram writes those bytes again.
#[test]
fn without_one_it_keeps_its_token_byte_for_byte() {
    let cases = [
        (empty_sheet(), SNXSCH_FORMAT_V1),
        (
            directive_display(empty_sheet()),
            SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        ),
        (net_parameters(empty_sheet()), SNXSCH_FORMAT_NET_PARAMETERS),
    ];
    for (plain, token) in cases {
        let text = save(&plain);
        assert_eq!(token_of(&text), token, "{text}");
        assert!(!text.contains("timing_diagrams"), "{text}");
        let with = with_diagram(plain.clone());
        assert_eq!(token_of(&save(&with)), SNXSCH_FORMAT_TIMING_DIAGRAMS);
        let mut removed = load(&save(&with));
        removed.drawings.clear();
        assert_eq!(save(&removed), text, "removed: the old bytes, {token}");
    }
}

/// 1.12 is 1.11 plus timing diagrams, on both token paths.
#[test]
fn net_parameters_and_a_diagram_write_1_12() {
    let sheet = with_diagram(net_parameters(directive_display(empty_sheet())));
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_TIMING_DIAGRAMS);
    for refs_only in [false, true] {
        assert_eq!(
            snxsch_token_for(&sheet, refs_only),
            SNXSCH_FORMAT_TIMING_DIAGRAMS,
            "refs_only {refs_only}"
        );
    }
    let again = load(&save(&sheet));
    assert_eq!(again.net_parameters, sheet.net_parameters);
    assert_eq!(again.drawings, sheet.drawings);
    let only_parameters = net_parameters(empty_sheet());
    assert_eq!(snxsch_token(&only_parameters), SNXSCH_FORMAT_NET_PARAMETERS);
    assert_eq!(
        snxsch_token_for(&only_parameters, true),
        SNXSCH_FORMAT_NET_PARAMETERS
    );
}

/// #3623: `size_mm` is a cache the app lays out again from the source on
/// read, but the file keeps whatever it holds: a stored size, stale or not,
/// reads back as written and a save writes the same bytes, with no token
/// change.
#[test]
fn a_stored_size_round_trips_byte_for_byte_whatever_it_holds() {
    for size in [[61.5, 22.75], [0.0, 0.0], [40.0, 10.0], [0.001, 9999.125]] {
        let mut sheet = empty_sheet();
        let mut t = diagram();
        t.size_mm = size;
        sheet.drawings.push(SchDrawing::TimingDiagram(t));
        let text = save(&sheet);
        assert_eq!(token_of(&text), SNXSCH_FORMAT_TIMING_DIAGRAMS, "{text}");
        let back = load(&text);
        let SchDrawing::TimingDiagram(read) = &back.drawings[0] else {
            panic!("a timing diagram");
        };
        assert_eq!(read.size_mm, size);
        assert_eq!(save(&back), text, "{size:?}");
    }
}

/// The WaveJSON is kept byte for byte, whatever it holds.
#[test]
fn the_source_round_trips_byte_for_byte() {
    let sources = [
        "{ signal: [] }".to_string(),
        "'''\"\"\"\\\n\\".to_string(),
        "line one\r\nline two\r\n\ttabbed\r\n".to_string(),
        "\nleading newline, trailing spaces   \n\n".to_string(),
        "U+2028 \u{2028} U+2029 \u{2029} NEL \u{85} BOM \u{feff}".to_string(),
        "controls \u{1}\u{7}\u{8}\u{b}\u{c}\u{1b}\u{7f} end".to_string(),
        "{ a: '''x''' }\r".to_string(),
        "x".repeat(1024 * 1024 + 1),
    ];
    for source in sources {
        let mut sheet = empty_sheet();
        let mut t = diagram();
        t.source = source.clone();
        sheet.drawings.push(SchDrawing::TimingDiagram(t));
        let text = save(&sheet);
        let back = load(&text);
        let SchDrawing::TimingDiagram(read) = &back.drawings[0] else {
            panic!("a timing diagram");
        };
        assert_eq!(read.source, source, "{text:.200}");
        assert_eq!(save(&load(&text)), text);
    }
}

/// `text` with `edit` applied to its first diagram row.
fn edited_row(text: &str, edit: impl FnOnce(&mut toml::Table)) -> String {
    let mut doc: toml::Value = toml::from_str(text).unwrap();
    let row = doc["extras"]["sheet"]["timing_diagrams"][0]
        .as_table_mut()
        .expect("a diagram row");
    edit(row);
    toml::to_string(&doc).unwrap()
}

/// Keys a newer build adds to a row or a binding are written back.
#[test]
fn unknown_row_keys_are_kept() {
    let text = save(&with_diagram(empty_sheet()));
    let newer = edited_row(&text, |row| {
        row.insert("theme".into(), toml::Value::String("print".into()));
        let binding = row["bindings"][0].as_table_mut().expect("a binding");
        binding.insert("scope".into(), toml::Value::String("board".into()));
    });
    let sheet = load(&newer);
    let SchDrawing::TimingDiagram(t) = &sheet.drawings[0] else {
        panic!("a timing diagram");
    };
    assert!(t.unknown.contains_key("theme"));
    assert!(t.bindings[0].unknown.contains_key("scope"));
    let again: toml::Value = toml::from_str(&save(&sheet)).unwrap();
    let row = &again["extras"]["sheet"]["timing_diagrams"][0];
    assert_eq!(row["theme"].as_str(), Some("print"));
    assert_eq!(row["bindings"][0]["scope"].as_str(), Some("board"));
}

/// A turn or scale no diagram takes is brought into range on load, one
/// repair each, never a refused sheet.
#[test]
fn an_out_of_range_turn_or_scale_is_repaired_and_reported() {
    let text = save(&with_diagram(empty_sheet()));
    let bad = edited_row(&text, |row| {
        row.insert("rotation".into(), toml::Value::Integer(7));
        row.insert("scale_percent".into(), toml::Value::Integer(5));
    });
    let mut sheet = load(&bad);
    let SchDrawing::TimingDiagram(t) = &sheet.drawings[0] else {
        panic!("a timing diagram");
    };
    assert_eq!((t.rotation, t.scale_percent), (3, 10));
    let repairs = sheet.take_load_repairs();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    assert!(matches!(
        &repairs[0],
        SheetLoadRepair::TimingValueRepaired {
            field: "rotation",
            old: 7,
            new: 3,
            ..
        }
    ));
    assert!(
        repairs[1].describe().contains("scale_percent 5"),
        "{repairs:?}"
    );
    let huge = edited_row(&text, |row| {
        row.insert("scale_percent".into(), toml::Value::Integer(99_999));
    });
    let clamped = load(&huge);
    let SchDrawing::TimingDiagram(t) = &clamped.drawings[0] else {
        panic!("a timing diagram");
    };
    assert_eq!(t.scale_percent, 1000);
}

/// A name round-trips exactly; an unnamed diagram writes no key and a row
/// without one reads as unnamed.
#[test]
fn the_name_round_trips_and_an_absent_one_reads_as_empty() {
    let unnamed = save(&with_diagram(empty_sheet()));
    assert!(!unnamed.contains("name = \"\""), "{unnamed}");
    let back = load(&unnamed);
    let SchDrawing::TimingDiagram(t) = &back.drawings[0] else {
        panic!("a timing diagram");
    };
    assert_eq!(t.name, "");
    for name in [
        "spi-read",
        "  two  spaces ",
        "quote \" and \\ slash",
        "spi-read",
    ] {
        let mut sheet = with_diagram(empty_sheet());
        if let Some(SchDrawing::TimingDiagram(t)) = sheet.drawings.first_mut() {
            t.name = name.to_string();
        }
        let text = save(&sheet);
        assert_eq!(load(&text).drawings, sheet.drawings, "{name:?}");
        assert_eq!(save(&load(&text)), text);
    }
}

/// A diagram is always drawn above the circuit: no placement entry is
/// written for it, even when the sheet held one.
#[test]
fn a_diagram_writes_no_placement() {
    let mut sheet = with_diagram(empty_sheet());
    sheet
        .drawing_placements
        .insert(Uuid::parse_str(DIAGRAM).unwrap(), DrawingPlacement::Above);
    let text = save(&sheet);
    assert!(!text.contains("drawing_placements"), "{text}");
}

fn older(current: &'static str, readable: &'static [&'static str]) -> FormatVersion {
    FormatVersion {
        current,
        readable,
        ..SNXSCH_VERSION
    }
}

#[test]
fn a_1_10_reader_opens_1_12_read_only() {
    let reader = older(SNXSCH_FORMAT_DIRECTIVE_DISPLAY, UP_TO_1_10);
    let token = SNXSCH_FORMAT_TIMING_DIAGRAMS;
    assert_eq!(reader.read(Some(token)).unwrap(), token);
    assert!(reader.is_newer_minor(token));
    assert!(reader.refuse_save(token).is_err());
}

#[test]
fn a_1_11_reader_opens_1_12_read_only() {
    const UP_TO_1_11: &[&str] = &[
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
    ];
    let reader = older(SNXSCH_FORMAT_NET_PARAMETERS, UP_TO_1_11);
    let token = SNXSCH_FORMAT_TIMING_DIAGRAMS;
    assert_eq!(reader.read(Some(token)).unwrap(), token);
    assert!(reader.is_newer_minor(token));
    assert!(reader.refuse_save(token).is_err());
    assert!(!SNXSCH_VERSION.is_newer_minor(token));
    assert!(SNXSCH_VERSION.is_newer_minor("snxsch/1.99"));
}

/// What a 1.11 build reads `[extras.sheet]` as: net parameters typed, the
/// diagram rows in its catch-all, written back unchanged.
#[test]
fn a_1_11_reader_keeps_the_rows_as_an_unknown_key_beside_net_parameters() {
    #[derive(serde::Deserialize, serde::Serialize)]
    struct OlderSheetExtras {
        #[serde(default)]
        net_parameters: std::collections::BTreeMap<String, Vec<NetParameter>>,
        #[serde(flatten)]
        unknown: std::collections::BTreeMap<String, toml::Value>,
    }
    let text = save(&with_diagram(net_parameters(empty_sheet())));
    let doc: toml::Value = toml::from_str(&text).unwrap();
    let sheet = doc["extras"]["sheet"].clone();
    let older: OlderSheetExtras = sheet.clone().try_into().unwrap();
    assert_eq!(older.net_parameters.len(), 1);
    assert!(older.unknown.contains_key("timing_diagrams"));
    assert_eq!(toml::Value::try_from(&older).unwrap(), sheet);
}
