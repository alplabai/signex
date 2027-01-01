//! #2212: a sheet of a project writes `snxsch/1.6` with refs only; a
//! standalone sheet keeps embedding its bodies, byte for byte.

use super::*;
use crate::format::{FormatError, SNXSCH_FORMAT_V1, SnxSchematic};
use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
use crate::schematic::{LibSymbol, Symbol};

fn body(id: &str, description: &str) -> LibSymbol {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "description": description,
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol")
}

/// A sheet placing `L:A` (version "1") as U1 and U2.
fn sheet_with_part() -> (SchematicSheet, String) {
    let mut sheet = crate::format::tests::empty_sheet();
    let key = sheet.embed_body(body("L:A", "1")).unwrap();
    for reference in ["U1", "U2"] {
        sheet.symbols.push(Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "L:A".into(),
            body_ref: key.clone(),
            reference: reference.into(),
            ..Default::default()
        });
    }
    (sheet, key)
}

fn table_of(sheet: &SchematicSheet) -> ProjectLibSymbols {
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("A.snxsch", sheet)]).unwrap();
    table
}

fn project(table: &ProjectLibSymbols) -> BodyStorage<'_> {
    BodyStorage::Project {
        table,
        project_file: "Proj.snxprj",
    }
}

#[test]
fn a_project_sheet_writes_1_6_with_refs_only_and_round_trips() {
    let (sheet, key) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.6\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(!text.contains("lib_symbols"), "no body in the file: {text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");

    let read = SnxSchematic::parse(&text).unwrap();
    assert!(read.sheet.unknown.bodies_pending);
    assert!(read.sheet.is_read_only(), "no pins until hydrated");
    assert!(!read.is_from_newer_minor(), "1.6 is this build's own");
    assert!(
        read.sheet.unknown.load_repairs.is_empty(),
        "not dangling yet"
    );
    // Written back unhydrated, the file is unchanged.
    assert_eq!(read.write_string().unwrap(), text);

    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    assert!(!hydrated.is_read_only());
    assert_eq!(hydrated.lib_symbols.get(&key), sheet.lib_symbols.get(&key));
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}

#[test]
fn a_standalone_sheet_keeps_embedding_byte_for_byte() {
    let (sheet, key) = sheet_with_part();
    let plain = SnxSchematic::new(sheet.clone()).write_string().unwrap();
    let embedded = SnxSchematic::new(sheet)
        .write_string_as(BodyStorage::Embedded)
        .unwrap();
    assert_eq!(plain, embedded);
    assert!(plain.starts_with(&format!("format = \"{SNXSCH_FORMAT_V1}\"")));
    assert!(!plain.contains("body_table"), "{plain}");
    assert!(plain.contains(&format!("[extras.sheet.lib_symbols.\"{key}\"]")));
    let back = SnxSchematic::parse(&plain).unwrap();
    assert!(!back.sheet.is_read_only());
    assert_eq!(back.write_string().unwrap(), plain);
}

#[test]
fn a_refs_only_save_is_refused_while_the_table_lacks_a_body() {
    let (sheet, key) = sheet_with_part();
    let empty = ProjectLibSymbols::default();
    let err = SnxSchematic::new(sheet)
        .write_string_as(project(&empty))
        .unwrap_err();
    assert!(
        matches!(&err, FormatError::BodyNotInProject { body_ref } if *body_ref == key),
        "{err:?}"
    );
}

#[test]
fn a_sheet_that_never_got_its_bodies_cannot_embed_them() {
    let (sheet, _) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    let read = SnxSchematic::parse(&text).unwrap();
    let err = read.write_string_as(BodyStorage::Embedded).unwrap_err();
    assert!(matches!(err, FormatError::BodiesNotLoaded), "{err:?}");
}

/// Opened without its project (copied out): a table that lacks the body
/// changes nothing, so the sheet stays read-only with its parts drawn as
/// missing bodies and no repair is made or reported.
#[test]
fn a_table_that_lacks_a_body_leaves_the_sheet_read_only() {
    let (sheet, _) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    let mut alone = SnxSchematic::parse(&text).unwrap().sheet;
    assert!(!ProjectLibSymbols::default().hydrate(&mut alone));
    assert!(alone.is_read_only());
    assert!(alone.take_load_repairs().is_empty());
    assert!(alone.body_of(&alone.symbols[0]).is_none());
}

/// A project file behind its sheets (reverted, restored from a backup)
/// holds another version of the part's library symbol only: the part is not
/// repointed to it, and the sheet stays read-only.
#[test]
fn a_partial_table_never_repoints_a_part_to_another_version() {
    let (sheet, key) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    let mut behind = ProjectLibSymbols::default();
    let other = behind.adopt(body("L:A", "older")).unwrap();
    assert_ne!(other, key);
    let mut read = SnxSchematic::parse(&text).unwrap();
    assert!(!behind.hydrate(&mut read.sheet));
    let sheet = &mut read.sheet;
    assert!(sheet.is_read_only(), "still waiting for its bodies");
    assert!(sheet.take_load_repairs().is_empty(), "nothing repointed");
    assert!(sheet.symbols.iter().all(|s| s.body_ref == key));
    assert!(sheet.lib_symbols.is_empty(), "no body was half given");
    // Written back as read, the file is unchanged.
    assert_eq!(read.write_string().unwrap(), text);
}

/// A body keyed by plain `lib_id` (built in code) is written as its own ref.
#[test]
fn a_body_keyed_by_lib_id_is_named_by_its_ref() {
    let mut sheet = crate::format::tests::empty_sheet();
    let b = body("L:B", "1");
    sheet.lib_symbols.insert("L:B".into(), b.clone());
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "L:B".into(),
        reference: "U3".into(),
        ..Default::default()
    });
    let table = table_of(&sheet);
    assert!(table.get(&b.body_ref()).is_some());
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    assert!(
        text.contains(&format!("body_ref = \"{}\"", b.body_ref())),
        "{text}"
    );
    let mut back = SnxSchematic::parse(&text).unwrap().sheet;
    table.hydrate(&mut back);
    assert_eq!(back.body_of(&back.symbols[0]), Some(&b));
}

/// An older build's policy: `snxsch/1.6` is a newer minor, so it opens the
/// sheet read-only and refuses its saves.
#[test]
fn a_1_4_build_opens_1_6_read_only() {
    let older = FormatVersion {
        current: crate::format::SNXSCH_FORMAT_BUS_STYLE,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            crate::format::SNXSCH_FORMAT_NO_ERC_RULES,
            crate::format::SNXSCH_FORMAT_REFINEMENT,
            crate::format::SNXSCH_FORMAT_BUS_STYLE,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::Refused,
    };
    let token = crate::format::SNXSCH_FORMAT_PROJECT_BODIES;
    assert_eq!(older.read(Some(token)).unwrap(), token);
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(token).is_err());
    assert!(!crate::format::SNXSCH_VERSION.is_newer_minor(token));
}

/// A `body_table` key in an older file is foreign and kept; a refs-only save
/// writes its own holder instead, so the key is written once.
#[test]
fn a_foreign_body_table_key_is_replaced_not_repeated() {
    let (sheet, _) = sheet_with_part();
    let table = table_of(&sheet);
    let plain = SnxSchematic::new(sheet).write_string().unwrap();
    let first = format!("format = \"{SNXSCH_FORMAT_V1}\"\n");
    assert!(plain.starts_with(&first), "{plain}");
    let foreign = plain.replacen(&first, &format!("{first}body_table = \"Old.snxprj\"\n"), 1);
    let read = SnxSchematic::parse(&foreign).unwrap();
    assert!(!read.sheet.is_read_only(), "a 1.1 file embeds its bodies");
    assert!(read.sheet.unknown.manifest.contains_key("body_table"));

    let text = read.write_string_as(project(&table)).unwrap();
    assert_eq!(text.matches("body_table = ").count(), 1, "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(SnxSchematic::parse(&text).is_ok());
}

/// A 1.6 sheet with no part needs no body from its project: it opens for
/// editing and a save writes the lowest token its content needs.
#[test]
fn a_1_6_sheet_with_no_part_opens_for_editing() {
    let token = crate::format::SNXSCH_FORMAT_PROJECT_BODIES;
    let (sheet, _) = sheet_with_part();
    let mut empty = sheet;
    empty.symbols.clear();
    empty.lib_symbols.clear();
    let plain = SnxSchematic::new(empty).write_string().unwrap();
    let first = format!("format = \"{SNXSCH_FORMAT_V1}\"\n");
    let text = plain.replacen(&first, &format!("format = \"{token}\"\n"), 1);
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.sheet.unknown.bodies_pending);
    assert!(!read.sheet.is_read_only());
    assert!(read.write_string().unwrap().starts_with(&first));
}

/// A project sheet holding a curve drawing (1.5 content) saved refs-only
/// writes `snxsch/1.6`, the project-bodies token, and the curve round-trips:
/// 1.6 carries every 1.5 drawing.
#[test]
fn a_project_sheet_with_a_curve_writes_1_6_and_keeps_the_curve() {
    use crate::schematic::{CurveShape, Point, SchCurve, SchDrawing};
    let (mut sheet, _) = sheet_with_part();
    let shape = CurveShape::Ellipse {
        center: Point::new(25.4, 25.4),
        radius_x: 7.62,
        radius_y: 5.08,
    };
    let curve = SchDrawing::Curve(SchCurve::new(uuid::Uuid::from_u128(9), shape, 0.25));
    sheet.drawings.push(curve);
    assert_eq!(
        crate::format::snxsch_token(&sheet),
        crate::format::SNXSCH_FORMAT_CURVES,
        "embedded, the curve alone needs 1.5"
    );
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.6\""), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.6 is this build's own");
    assert_eq!(read.sheet.drawings, sheet.drawings, "the curve round-trips");
    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}

/// #2664: a project sheet whose Net Blanket asks for a board pour writes
/// `snxsch/1.8` with refs only, names its holder, and reads back waiting for
/// its bodies as a 1.6 sheet does.
#[test]
fn a_project_sheet_with_a_blanket_board_pour_writes_1_8_with_refs_only() {
    use crate::schematic::{BlanketBoardPour, BlanketPour, Point, SchDirective};
    let (mut sheet, key) = sheet_with_part();
    sheet.directives.push(SchDirective::Blanket {
        uuid: uuid::Uuid::from_u128(0x21),
        start: Point::new(0.0, 0.0),
        end: Point::new(25.4, 25.4),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: Some(BlanketBoardPour::of_net("GND")),
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    });
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.8\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.8 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.directives, sheet.directives);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}

/// #3397: a project sheet with a directive Display other than Box writes
/// `snxsch/1.10` with refs only, names its holder, and reads back waiting for
/// its bodies as a 1.6 sheet does.
#[test]
fn a_project_sheet_with_a_directive_display_writes_1_10_with_refs_only() {
    use crate::schematic::{DirectiveDisplay, Point, SchDirective};
    let (mut sheet, key) = sheet_with_part();
    sheet.directives.push(SchDirective::DiffPair {
        uuid: uuid::Uuid::from_u128(0x22),
        position: Point::new(5.08, 5.08),
        class: None,
        display: DirectiveDisplay::Tag,
        color: None,
    });
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.10\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.10 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.directives, sheet.directives);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
}

/// #3559: a project sheet with a net parameter writes `snxsch/1.11` with refs
/// only, names its holder, and reads back waiting for its bodies as a 1.6
/// sheet does, never with its holder dropped to a foreign key; hydrated, it
/// writes the same bytes again.
#[test]
fn a_project_sheet_with_net_parameters_writes_1_11_with_refs_only() {
    use crate::schematic::NetParameter;
    let (mut sheet, key) = sheet_with_part();
    sheet.net_parameters.insert(
        "+3V3".to_string(),
        vec![NetParameter {
            name: "Voltage".to_string(),
            value: "3.3 V".to_string(),
        }],
    );
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.11\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.11 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert!(read.sheet.is_read_only(), "no pins until hydrated");
    assert_eq!(
        read.sheet.unknown.body_table.as_deref(),
        Some("Proj.snxprj")
    );
    assert_eq!(read.sheet.net_parameters, sheet.net_parameters);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    assert!(!hydrated.is_read_only());
    assert_eq!(hydrated.lib_symbols.get(&key), sheet.lib_symbols.get(&key));
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}

/// #3522: a project sheet with a timing diagram writes `snxsch/1.12` with
/// refs only, names its holder, and reads back waiting for its bodies as a
/// 1.6 sheet does; hydrated, it writes the same bytes again.
#[test]
fn a_project_sheet_with_a_timing_diagram_writes_1_12_with_refs_only() {
    use crate::schematic::{Point, SchDrawing, SchTimingDiagram};
    let (mut sheet, key) = sheet_with_part();
    let diagram = SchTimingDiagram::new(
        uuid::Uuid::from_u128(0x23),
        Point::new(10.16, 10.16),
        "{ signal: [{ name: \"clk\", wave: \"p..\" }] }".to_string(),
        [40.0, 12.5],
    );
    sheet.drawings.push(SchDrawing::TimingDiagram(diagram));
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.12\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");
    let read = SnxSchematic::parse(&text).unwrap();
    assert!(!read.is_from_newer_minor(), "1.12 is this build's own");
    assert!(read.sheet.unknown.bodies_pending);
    assert_eq!(read.sheet.drawings, sheet.drawings);
    assert_eq!(read.write_string().unwrap(), text, "unhydrated, unchanged");
    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}
