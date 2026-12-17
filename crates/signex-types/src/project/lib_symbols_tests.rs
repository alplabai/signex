//! #2212 (DECISIONS 2026-11-27): the project's library symbol body table,
//! its `snxprj/1.3` token and the migration of embedded sheet bodies.

use super::*;
use crate::format::SnxSchematic;
use crate::project::{
    ProjectData, SNXPRJ_FORMAT_LIB_SYMBOLS, SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL, SNXPRJ_FORMAT_V1,
    encode_project, parse_project, snxprj_token, write_project,
};
use crate::schematic::{AuthoredFill, Symbol};
use serde_json::{Value, json};

fn body(id: &str, description: &str) -> LibSymbol {
    serde_json::from_value(json!({
        "id": id,
        "description": description,
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol")
}

fn placed(sheet: &mut SchematicSheet, version: LibSymbol, reference: &str) -> String {
    let lib_id = version.id.clone();
    let key = sheet.embed_body(version).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id,
        body_ref: key.clone(),
        reference: reference.into(),
        ..Default::default()
    });
    key
}

/// `sheet` as a file of `token`, read back: the migration's input.
fn read_as(sheet: SchematicSheet, token: &str) -> SchematicSheet {
    let text = SnxSchematic::new(sheet).write_string().unwrap();
    let text = text.replacen(
        "format = \"snxsch/1.1\"",
        &format!("format = \"{token}\""),
        1,
    );
    assert!(text.starts_with(&format!("format = \"{token}\"")), "{text}");
    SnxSchematic::parse(&text).unwrap().sheet
}

fn write_raw(dir: &std::path::Path, body: &Value) -> std::path::PathBuf {
    let path = dir.join("Proj.snxprj");
    std::fs::write(&path, body.to_string()).unwrap();
    path
}

fn bare() -> Value {
    json!({"name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null})
}

#[test]
fn a_project_with_a_table_writes_snxprj_1_3_and_round_trips_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    let key = data.lib_symbols.adopt(body("L:A", "1")).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_LIB_SYMBOLS));
    assert_eq!(saved["lib_symbols"]["current"]["L:A"], json!(key));

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor());
    assert_eq!(back.lib_symbols, data.lib_symbols);
    assert_eq!(back.lib_symbols.current_ref("L:A"), Some(key.as_str()));
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");
}

#[test]
fn a_project_without_a_table_stays_snxprj_1_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let data = parse_project(&path).unwrap();
    assert!(data.lib_symbols.is_empty());
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_V1));
    assert!(saved.get("lib_symbols").is_none());
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first);
}

/// The bodies read from the file are on disk; one adopted since is not
/// until a save says so.
#[test]
fn only_bodies_read_or_saved_count_as_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    let mut sheet = SchematicSheet::default();
    placed(&mut sheet, body("L:A", "1"), "U1");
    data.lib_symbols
        .hoist_sheets([("A.snxsch", &sheet)])
        .unwrap();
    assert!(data.lib_symbols.holds_every_body_of(&sheet));
    assert!(!data.lib_symbols.on_disk_holds_every_body_of(&sheet));
    write_project(&path, &data).unwrap();
    let back = parse_project(&path).unwrap();
    assert!(back.lib_symbols.on_disk_holds_every_body_of(&sheet));
    let refs: Vec<String> = data.lib_symbols.refs().map(str::to_owned).collect();
    data.lib_symbols.note_on_disk(refs);
    assert!(data.lib_symbols.on_disk_holds_every_body_of(&sheet));
}

/// A 3-sheet project of 1.1 and 1.4 sheets: every body is hoisted once, the
/// identical bodies of two sheets are one entry, and a library symbol with
/// one version gets it as current.
#[test]
fn migration_hoists_each_body_once_and_dedupes_identical_ones() {
    let mut a = SchematicSheet::default();
    let shared = placed(&mut a, body("L:R", "1"), "R1");
    let mut b = SchematicSheet::default();
    assert_eq!(placed(&mut b, body("L:R", "1"), "R2"), shared);
    let only_c = placed(&mut b, body("L:C", "1"), "C1");
    let mut c = SchematicSheet::default();
    placed(&mut c, body("L:R", "1"), "R3");
    let sheets = [
        ("a.snxsch", read_as(a, "snxsch/1.1")),
        ("b.snxsch", read_as(b, "snxsch/1.4")),
        ("c.snxsch", read_as(c, "snxsch/1.1")),
    ];
    let mut table = ProjectLibSymbols::default();
    let added = table
        .hoist_sheets(sheets.iter().map(|(n, s)| (*n, s)))
        .unwrap();
    assert_eq!(added, 2);
    assert_eq!(table.refs().count(), 2);
    assert_eq!(table.current_ref("L:R"), Some(shared.as_str()));
    assert_eq!(table.current_ref("L:C"), Some(only_c.as_str()));
    assert!(sheets.iter().all(|(_, s)| table.holds_every_body_of(s)));
    // A second pass finds nothing new.
    assert_eq!(
        table.hoist_sheets(sheets.iter().map(|(n, s)| (*n, s))),
        Ok(0)
    );
}

/// Two different bodies of one library symbol (open point 2): both are kept,
/// no current is guessed, the library symbol reads as mixed; Update then
/// names one current.
#[test]
fn migration_keeps_both_versions_and_guesses_no_current() {
    let mut a = SchematicSheet::default();
    let old = placed(&mut a, body("L:R", "old"), "R1");
    let mut b = SchematicSheet::default();
    let new = placed(&mut b, body("L:R", "new"), "R2");
    let mut table = ProjectLibSymbols::default();
    table
        .hoist_sheets([("a.snxsch", &a), ("b.snxsch", &b)])
        .unwrap();
    assert!(table.is_mixed("L:R"));
    assert_eq!(table.mixed_lib_ids(), ["L:R"]);
    assert_eq!(table.current_ref("L:R"), None);
    assert!(table.get(&old).is_some() && table.get(&new).is_some());
    assert_eq!(table.adopt(body("L:R", "new")), Ok(new.clone()));
    assert_eq!(table.current_ref("L:R"), Some(new.as_str()));
}

/// The real path hoists one sheet per save (#3301): the second version,
/// hoisted by a later save, drops the current the first save set, and the
/// written `.snxprj` names no current for the mixed library symbol.
#[test]
fn migration_across_separate_saves_guesses_no_current() {
    let mut a = SchematicSheet::default();
    let old = placed(&mut a, body("L:R", "old"), "R1");
    placed(&mut a, body("L:C", "1"), "C1");
    let mut b = SchematicSheet::default();
    let new = placed(&mut b, body("L:R", "new"), "R2");
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("a.snxsch", &a)]).unwrap();
    assert_eq!(table.current_ref("L:R"), Some(old.as_str()));
    table.hoist_sheets([("b.snxsch", &b)]).unwrap();
    assert!(table.is_mixed("L:R"));
    assert_eq!(table.current_ref("L:R"), None);
    assert!(table.current_ref("L:C").is_some(), "one version keeps it");
    assert!(table.get(&old).is_some() && table.get(&new).is_some());
    // Saving the first sheet again changes nothing.
    assert_eq!(table.hoist_sheets([("a.snxsch", &a)]), Ok(0));
    assert_eq!(table.current_ref("L:R"), None);

    let mut data: ProjectData = serde_json::from_value(bare()).unwrap();
    data.lib_symbols = table;
    let saved: Value = serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    assert!(saved["lib_symbols"]["current"].get("L:R").is_none());
}

/// Two different bodies under one body ref are refused, naming both sheets,
/// and nothing is hoisted.
#[test]
fn a_body_ref_collision_is_refused_naming_both_sheets() {
    let mut a = SchematicSheet::default();
    let key = placed(&mut a, body("L:R", "1"), "R1");
    let mut b = SchematicSheet::default();
    b.lib_symbols.insert(key.clone(), body("L:R", "forged"));
    let mut table = ProjectLibSymbols::default();
    let err = table
        .hoist_sheets([("a.snxsch", &a), ("b.snxsch", &b)])
        .unwrap_err();
    assert_eq!(
        err,
        HoistCollision {
            body_ref: key.clone(),
            first: Some("a.snxsch".into()),
            second: "b.snxsch".into(),
        }
    );
    let text = err.to_string();
    assert!(
        text.contains("a.snxsch") && text.contains("b.snxsch"),
        "{text}"
    );
    assert!(table.is_empty(), "all or nothing");
    // Against the table itself, the sheet is named and the table is kept.
    table.hoist_sheets([("a.snxsch", &a)]).unwrap();
    let err = table.hoist_sheets([("b.snxsch", &b)]).unwrap_err();
    assert_eq!(err.first, None);
    assert_eq!(table.get(&key), a.lib_symbols.get(&key));
}

#[test]
fn an_unreadable_table_is_kept_as_written_and_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let mut raw = bare();
    raw["format"] = json!(SNXPRJ_FORMAT_LIB_SYMBOLS);
    raw["lib_symbols"] = json!("not a table");
    let path = write_raw(dir.path(), &raw);
    let data: ProjectData = parse_project(&path).unwrap();
    assert!(data.has_unreadable_lib_symbols());
    assert!(data.lib_symbols.is_empty());
    let saved: Value = serde_json::from_slice(&encode_project(&data).unwrap()).unwrap();
    assert_eq!(saved["lib_symbols"], json!("not a table"));
    assert_eq!(
        saved["format"],
        json!(SNXPRJ_FORMAT_LIB_SYMBOLS),
        "still 1.3"
    );
}

#[test]
fn the_refs_a_save_wrote_are_read_from_its_bytes() {
    let mut data: ProjectData = serde_json::from_value(bare()).unwrap();
    assert!(written_body_refs(&encode_project(&data).unwrap()).is_empty());
    let key = data.lib_symbols.adopt(body("L:A", "1")).unwrap();
    assert_eq!(written_body_refs(&encode_project(&data).unwrap()), [key]);
    assert!(written_body_refs(b"{\"lib_symbols\": \"not a table\"}").is_empty());
}

/// A body read back from the `.snxprj` is the same version, bit for bit, on
/// 16-17 digit values (a mil conversion, a rotation): its body ref still
/// matches its key, so the next save hits no false collision.
#[test]
fn a_body_with_long_decimals_reads_back_as_the_same_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    let mut keys = Vec::new();
    for (n, offset) in [
        // 2.5400000000000005, one step above 2.54.
        2.54_f64 + 2.0 * f64::EPSILON,
        0.1 + 0.2,
        30.0_f64.to_radians().sin() * 25.4,
        25.4 / 3.0,
        0.7_f64.sqrt(),
    ]
    .into_iter()
    .enumerate()
    {
        let version: LibSymbol = serde_json::from_value(json!({
            "id": format!("L:{n}"),
            "pin_name_offset": offset,
        }))
        .expect("lib symbol");
        keys.push((data.lib_symbols.adopt(version.clone()).unwrap(), version));
    }
    write_project(&path, &data).unwrap();
    let back = parse_project(&path).unwrap();
    for (key, version) in &keys {
        let read = back.lib_symbols.get(key).expect("held");
        assert!(read.same_version(version), "{key}");
        assert_eq!(&read.body_ref(), key);
        assert!(back.lib_symbols.check(version).is_ok(), "{key}");
    }
}

/// `body` with one rectangle whose fill the author set to `authored`.
fn with_rectangle(mut body: LibSymbol, authored: Option<AuthoredFill>) -> LibSymbol {
    use crate::schematic::{FillType, Graphic, LibGraphic, Point};
    body.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-2.0, -2.0),
            end: Point::new(2.0, 2.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: authored,
    });
    body
}

/// Caner (2026-11-29): a table body with an explicit No fill (#2511) writes
/// `snxprj/1.4`, since a library graphic keeps no unknown keys and a build
/// that reads up to 1.3 would drop the fill on save; the No fill round-trips
/// byte for byte. A table without one writes 1.3, and a build that reads up
/// to 1.3 opens a 1.4 project read-only.
#[test]
fn a_table_body_with_an_explicit_no_fill_writes_snxprj_1_4_and_round_trips() {
    use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    let plain = with_rectangle(body("L:A", "1"), None);
    data.lib_symbols.adopt(plain).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS, "no No fill");

    let key = data
        .lib_symbols
        .adopt(with_rectangle(body("L:B", "1"), Some(AuthoredFill::NoFill)))
        .unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL));

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "1.4 is this build's own");
    let read = back.lib_symbols.get(&key).expect("held");
    assert!(
        read.graphics[0].is_explicitly_unfilled(),
        "the No fill is kept"
    );
    assert_eq!(back.lib_symbols, data.lib_symbols);
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");

    let up_to_1_3 = FormatVersion {
        current: SNXPRJ_FORMAT_LIB_SYMBOLS,
        readable: &["snxprj/1", "snxprj/1.1", SNXPRJ_FORMAT_LIB_SYMBOLS],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
    };
    let newer = SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL;
    assert!(up_to_1_3.is_newer_minor(newer));
    assert!(up_to_1_3.refuse_save(newer).is_err());
}

/// #3229: a table body with a pin carrying a second inside-edge mark writes
/// `snxprj/1.5`, since a library pin keeps no unknown keys and a build that
/// reads up to 1.4 would drop the mark on save; the mark round-trips byte for
/// byte, a table without one keeps 1.3, and a 1.4 build opens it read-only.
#[test]
fn a_table_body_with_a_pin_inside_mark_writes_snxprj_1_5_and_round_trips() {
    use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
    use crate::project::SNXPRJ_FORMAT_PIN_INSIDE_MARKS;
    use crate::schematic::{LibPin, Pin, PinDirection, PinInsideMark, PinShapeStyle, Point};
    let dir = tempfile::tempdir().unwrap();
    let path = write_raw(dir.path(), &bare());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:A", "1")).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS, "no mark");

    let mut marked = body("L:B", "1");
    marked.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Input,
            shape_style: PinShapeStyle::InvertedBubble,
            inside_mark: Some(PinInsideMark::Schmitt),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: String::new(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    let key = data.lib_symbols.adopt(marked).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_PIN_INSIDE_MARKS);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_PIN_INSIDE_MARKS));

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "1.5 is this build's own");
    let read = back.lib_symbols.get(&key).expect("held");
    assert_eq!(read.pins[0].pin.inside_mark, Some(PinInsideMark::Schmitt));
    assert_eq!(read.pins[0].pin.shape_style, PinShapeStyle::InvertedBubble);
    assert_eq!(back.lib_symbols, data.lib_symbols);
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");

    let up_to_1_4 = FormatVersion {
        current: SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
        readable: &[
            "snxprj/1",
            "snxprj/1.1",
            SNXPRJ_FORMAT_LIB_SYMBOLS,
            SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
    };
    assert!(up_to_1_4.is_newer_minor(SNXPRJ_FORMAT_PIN_INSIDE_MARKS));
    assert!(
        up_to_1_4
            .refuse_save(SNXPRJ_FORMAT_PIN_INSIDE_MARKS)
            .is_err()
    );
}

/// `body` with a rectangle whose start x is `x`.
fn with_corner_x(body: LibSymbol, x: f64) -> LibSymbol {
    use crate::schematic::{Graphic, Point};
    let mut body = with_rectangle(body, None);
    if let Graphic::Rectangle { start, .. } = &mut body.graphics[0].graphic {
        *start = Point::new(x, -2.0);
    }
    body
}

/// #3320 (the #828 guard on the body path): a body coordinate that is NaN
/// or infinite refuses the `.snxprj` save, naming the body ref, instead of
/// reaching the file as `null`, which would leave the table unreadable and
/// every `snxsch/1.6` sheet read-only. The file on disk keeps what it held.
#[test]
fn a_non_finite_body_coordinate_refuses_the_save_and_writes_nothing() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let dir = tempfile::tempdir().unwrap();
        let path = write_raw(dir.path(), &bare());
        let mut data = parse_project(&path).unwrap();
        data.lib_symbols
            .adopt(with_rectangle(body("L:A", "1"), None))
            .unwrap();
        write_project(&path, &data).unwrap();
        let before = std::fs::read(&path).unwrap();

        let key = data
            .lib_symbols
            .adopt(with_corner_x(body("L:B", "1"), bad))
            .unwrap();
        let error = encode_project(&data).expect_err("a non-finite body is refused");
        let text = error.to_string();
        assert!(text.contains(&key), "{bad}: names the body ref: {text}");
        assert!(text.contains("non-finite"), "{bad}: {text}");
        assert!(write_project(&path, &data).is_err(), "{bad}");
        assert_eq!(std::fs::read(&path).unwrap(), before, "{bad}: file kept");
        let back = parse_project(&path).unwrap();
        assert!(!back.has_unreadable_lib_symbols(), "{bad}: table readable");
    }
}

/// The guard refuses only NaN and infinity: a large finite coordinate
/// still saves.
#[test]
fn a_finite_body_coordinate_still_saves() {
    let mut data: ProjectData = serde_json::from_value(bare()).unwrap();
    let key = data
        .lib_symbols
        .adopt(with_corner_x(body("L:A", "1"), -1.0e300))
        .unwrap();
    assert_eq!(written_body_refs(&encode_project(&data).unwrap()), [key]);
}

/// #3301: a table gives bodies unless it is unreadable or from a newer minor.
#[test]
fn a_table_gives_bodies_unless_unreadable_or_from_a_newer_minor() {
    let dir = tempfile::tempdir().unwrap();
    let read = |raw: &Value| parse_project(&write_raw(dir.path(), raw)).unwrap();

    assert!(read(&bare()).gives_bodies());

    let mut unreadable = bare();
    unreadable["format"] = json!(SNXPRJ_FORMAT_LIB_SYMBOLS);
    unreadable["lib_symbols"] = json!("not a table");
    assert!(!read(&unreadable).gives_bodies());

    let mut newer = bare();
    newer["format"] = json!("snxprj/1.99");
    let data = read(&newer);
    assert!(data.is_from_newer_minor());
    assert!(!data.gives_bodies());
}
