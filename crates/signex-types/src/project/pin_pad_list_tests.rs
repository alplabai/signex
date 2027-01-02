//! #4424: a table body with a pin that lists several pads writes
//! `snxprj/1.11`; the list round-trips as written, byte for byte, a table
//! without one keeps its lower token, and a build that reads up to 1.10 opens
//! it read-only.

use crate::format_version::FormatVersion;
use crate::project::{
    SNXPRJ_FORMAT_BODY_TEXT_FAMILY, SNXPRJ_FORMAT_LIB_SYMBOLS, SNXPRJ_FORMAT_PIN_PAD_LISTS,
    SNXPRJ_VERSION, parse_project, snxprj_token, write_project,
};
use crate::schematic::{LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point};
use serde_json::{Value, json};

fn body(id: &str, number: &str) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(json!({ "id": id })).expect("lib symbol");
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "GND".into(),
            number: number.into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    lib
}

fn project_file(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("Proj.snxprj");
    let bare = json!({"name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null});
    std::fs::write(&path, bare.to_string()).unwrap();
    path
}

#[test]
fn a_table_body_with_a_pad_list_writes_snxprj_1_11_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:A", "1")).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS, "no list");

    let key = data.lib_symbols.adopt(body("L:B", "A6, B6")).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_PIN_PAD_LISTS);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_PIN_PAD_LISTS));

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "1.11 is this build's own");
    let read = back.lib_symbols.get(&key).expect("held");
    assert_eq!(read.pins[0].pin.number, "A6, B6");
    assert_eq!(read.pins[0].pin.pads(), vec!["A6", "B6"]);
    assert_eq!(back.lib_symbols, data.lib_symbols);
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");
}

/// A project whose table has no pad list keeps its token, byte for byte.
#[test]
fn a_table_without_a_pad_list_keeps_its_token_and_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:A", "1")).unwrap();
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_LIB_SYMBOLS));
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");
}

/// `body` with a text of its own font family, content of 1.10, trunk's
/// newest token before pad lists.
fn body_with_family(number: &str) -> LibSymbol {
    use crate::schematic::{Graphic, LibGraphic};
    let mut lib = body("L:F", number);
    lib.graphics.push(LibGraphic {
        unit: 1,
        body_style: 1,
        graphic: Graphic::Text {
            text: "VREF".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            bold: false,
            italic: false,
            font_family: Some("Roboto".into()),
            justify_h: Default::default(),
            justify_v: Default::default(),
        },
        authored_fill: None,
    });
    lib
}

/// With a 1.10 body text family in the table a pad list still writes 1.11;
/// renumbering the pin to one pad writes 1.10 again, byte for byte the save
/// of the same project that never had the list.
#[test]
fn a_pad_list_sits_on_the_newest_token_and_falls_back_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body_with_family("1,10")).unwrap();
    write_project(&path, &data).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_PIN_PAD_LISTS));

    // The renumbered body is a new version; the table holds it in place of
    // the listed one, as an Update of the body does.
    let mut back = parse_project(&path).unwrap();
    back.lib_symbols = Default::default();
    back.lib_symbols.adopt(body_with_family("1")).unwrap();
    assert_eq!(snxprj_token(&back), SNXPRJ_FORMAT_BODY_TEXT_FAMILY);
    write_project(&path, &back).unwrap();
    let lowered = std::fs::read(&path).unwrap();

    let fresh_dir = tempfile::tempdir().unwrap();
    let fresh_path = project_file(fresh_dir.path());
    let mut fresh = parse_project(&fresh_path).unwrap();
    fresh.lib_symbols.adopt(body_with_family("1")).unwrap();
    write_project(&fresh_path, &fresh).unwrap();
    assert_eq!(
        lowered,
        std::fs::read(&fresh_path).unwrap(),
        "byte for byte"
    );
}

/// A build that reads up to 1.10 sees 1.11 as a newer minor and refuses to
/// save it.
#[test]
fn a_build_before_1_11_opens_a_table_pad_list_read_only() {
    let readable = SNXPRJ_VERSION.readable;
    let family = (readable.iter())
        .position(|token| *token == SNXPRJ_FORMAT_BODY_TEXT_FAMILY)
        .unwrap();
    let up_to_1_10 = FormatVersion {
        current: SNXPRJ_FORMAT_BODY_TEXT_FAMILY,
        readable: &readable[..=family],
        ..SNXPRJ_VERSION
    };
    assert!(!up_to_1_10.readable.contains(&SNXPRJ_FORMAT_PIN_PAD_LISTS));
    assert!(up_to_1_10.is_newer_minor(SNXPRJ_FORMAT_PIN_PAD_LISTS));
    assert!(up_to_1_10.read(Some(SNXPRJ_FORMAT_PIN_PAD_LISTS)).is_ok());
    assert!(up_to_1_10.refuse_save(SNXPRJ_FORMAT_PIN_PAD_LISTS).is_err());
}
