//! #4367: a table body holding a picture writes `snxprj/1.9`; the picture
//! round-trips byte for byte, a table without one keeps its lower token, and
//! a build that reads up to 1.8 opens it read-only.

use crate::format_version::FormatVersion;
use crate::project::{
    SNXPRJ_FORMAT_BOM_PICKS, SNXPRJ_FORMAT_LIB_SYMBOLS, SNXPRJ_FORMAT_SYMBOL_IMAGES,
    SNXPRJ_VERSION, parse_project, snxprj_token, write_project,
};
use crate::schematic::{Graphic, LibGraphic, LibSymbol, Point, SchImage};
use serde_json::{Value, json};

fn body(id: &str, with_picture: bool) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(json!({ "id": id })).expect("lib symbol");
    if with_picture {
        let mut image = SchImage::new(
            uuid::Uuid::from_u128(3),
            Point::new(0.0, 0.0),
            (2.54, 2.54),
            "assets/images/logo.svg".into(),
            "1e".repeat(32),
        );
        image.keep_aspect = false;
        lib.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Image(image),
            authored_fill: None,
        });
    }
    lib
}

fn project_file(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("Proj.snxprj");
    let bare = json!({"name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null});
    std::fs::write(&path, bare.to_string()).unwrap();
    path
}

#[test]
fn a_table_body_with_a_picture_writes_snxprj_1_9_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:A", false)).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_LIB_SYMBOLS, "no picture");

    let key = data.lib_symbols.adopt(body("L:B", true)).unwrap();
    assert_eq!(snxprj_token(&data), SNXPRJ_FORMAT_SYMBOL_IMAGES);
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_SYMBOL_IMAGES));

    let back = parse_project(&path).unwrap();
    assert!(!back.is_from_newer_minor(), "1.9 is this build's own");
    assert!(back.lib_symbols.get(&key).expect("held").has_images());
    assert_eq!(back.lib_symbols, data.lib_symbols);
    write_project(&path, &back).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");
}

/// A project whose table holds no picture keeps its token, byte for byte.
#[test]
fn a_table_without_a_picture_keeps_its_token_and_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:A", false)).unwrap();
    write_project(&path, &data).unwrap();
    let first = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_LIB_SYMBOLS));
    write_project(&path, &parse_project(&path).unwrap()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first, "byte for byte");
}

/// #4367 review: the token follows the content, it does not stick. Once the
/// table holds no picture any more, the save writes the lower token again.
#[test]
fn a_table_whose_last_picture_is_gone_writes_its_lower_token_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = project_file(dir.path());
    let mut data = parse_project(&path).unwrap();
    data.lib_symbols.adopt(body("L:B", true)).unwrap();
    write_project(&path, &data).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_SYMBOL_IMAGES));

    // The body leaves the table and a body without the picture takes its place.
    let mut back = parse_project(&path).unwrap();
    back.lib_symbols = Default::default();
    back.lib_symbols.adopt(body("L:B", false)).unwrap();
    assert!(!back.lib_symbols.has_symbol_images());
    assert_eq!(snxprj_token(&back), SNXPRJ_FORMAT_LIB_SYMBOLS);
    write_project(&path, &back).unwrap();

    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["format"], json!(SNXPRJ_FORMAT_LIB_SYMBOLS), "lowered");
    assert!(!parse_project(&path).unwrap().is_from_newer_minor());
}

/// A build that reads up to 1.8 sees 1.9 as a newer minor and refuses to save.
#[test]
fn a_build_before_1_9_opens_a_table_picture_read_only() {
    let readable = SNXPRJ_VERSION.readable;
    // Cut at 1.9 itself, not at the end: later tokens follow it.
    let images_at = (readable.iter())
        .position(|t| *t == SNXPRJ_FORMAT_SYMBOL_IMAGES)
        .expect("1.9 is read");
    let up_to_1_8 = FormatVersion {
        current: SNXPRJ_FORMAT_BOM_PICKS,
        readable: &readable[..images_at],
        ..SNXPRJ_VERSION
    };
    assert!(!up_to_1_8.readable.contains(&SNXPRJ_FORMAT_SYMBOL_IMAGES));
    assert!(up_to_1_8.is_newer_minor(SNXPRJ_FORMAT_SYMBOL_IMAGES));
    assert!(up_to_1_8.read(Some(SNXPRJ_FORMAT_SYMBOL_IMAGES)).is_ok());
    assert!(up_to_1_8.refuse_save(SNXPRJ_FORMAT_SYMBOL_IMAGES).is_err());
}
