//! A picture in an embedded library body (#4367) writes `snxsch/1.16`; a
//! sheet without one keeps its bytes and its lower token; a refs-only save
//! carries no body and so no 1.16; a build that reads up to 1.15 sees a newer
//! minor.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{Graphic, LibGraphic, LibSymbol, Point, SchImage, Symbol};

fn picture() -> SchImage {
    let mut image = SchImage::new(
        uuid::Uuid::from_u128(9),
        Point::new(-2.54, -1.27),
        (5.08, 2.54),
        "assets/images/logo.png".into(),
        "0f".repeat(32),
    );
    image.source_px = Some([64, 32]);
    image.border = true;
    image
}

fn body(with_picture: bool) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.08, -2.54),
            end: Point::new(5.08, 2.54),
            width: 0.254,
            fill: Default::default(),
        },
        authored_fill: None,
    });
    if with_picture {
        lib.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Image(picture()),
            authored_fill: None,
        });
    }
    lib
}

fn sheet_with(lib: LibSymbol) -> crate::schematic::SchematicSheet {
    let mut sheet = empty_sheet();
    let lib_id = lib.id.clone();
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id,
        body_ref,
        ..Default::default()
    });
    sheet
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

/// The picture survives a save and a load with every field, the file says
/// 1.16 and a second save is byte for byte the first.
#[test]
fn a_body_picture_round_trips_as_snxsch_1_16() {
    let text = SnxSchematic::new(sheet_with(body(true)))
        .write_string()
        .unwrap();
    assert!(
        starts_with_token(&text, SNXSCH_FORMAT_SYMBOL_IMAGES),
        "{text}"
    );
    let back = SnxSchematic::parse(&text).unwrap();
    assert!(!back.is_from_newer_minor(), "1.16 is this build's own");
    let lib = back.sheet.lib_symbols.values().next().unwrap();
    assert_eq!(lib.images().collect::<Vec<_>>(), vec![&picture()]);
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");
}

/// A sheet whose bodies hold no picture keeps its token and bytes.
#[test]
fn a_sheet_without_a_body_picture_keeps_its_token_and_bytes() {
    let text = SnxSchematic::new(sheet_with(body(false)))
        .write_string()
        .unwrap();
    assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
    assert!(!text.contains("type = \"image\""), "{text}");
    let back = SnxSchematic::parse(&text).unwrap();
    assert_eq!(back.write_string().unwrap(), text, "byte for byte");
}

/// The embedding rule picks 1.16 from content: a sheet whose last picture is
/// removed goes back to the lower token.
#[test]
fn the_picture_decides_the_embedded_token_and_its_removal_lowers_it() {
    let sheet = sheet_with(body(true));
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_SYMBOL_IMAGES);
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, false),
        SNXSCH_FORMAT_SYMBOL_IMAGES
    );
    let text = SnxSchematic::new(sheet).write_string().unwrap();
    let mut back = SnxSchematic::parse(&text).unwrap().sheet;
    back.lib_symbols = sheet_with(body(false)).lib_symbols;
    assert_eq!(snxsch_token(&back), SNXSCH_FORMAT_V1);
}

/// A refs-only save puts the bodies in the project's table, so the sheet
/// itself never says 1.16.
#[test]
fn a_refs_only_save_does_not_write_1_16() {
    let sheet = sheet_with(body(true));
    assert_eq!(
        super::sch_token::snxsch_token_for(&sheet, true),
        SNXSCH_FORMAT_PROJECT_BODIES
    );
}

/// A build that reads up to 1.15 sees 1.16 as a newer minor.
#[test]
fn a_build_before_1_16_sees_a_newer_minor() {
    let readable = SNXSCH_VERSION.readable;
    // The tokens up to 1.15, whatever minors came after 1.16.
    let look = (readable.iter())
        .position(|token| *token == SNXSCH_FORMAT_DIRECTIVE_LOOK)
        .unwrap();
    let before = FormatVersion {
        current: SNXSCH_FORMAT_DIRECTIVE_LOOK,
        readable: &readable[..=look],
        ..SNXSCH_VERSION
    };
    assert!(!before.readable.contains(&SNXSCH_FORMAT_SYMBOL_IMAGES));
    assert!(before.is_newer_minor(SNXSCH_FORMAT_SYMBOL_IMAGES));
    assert!(before.refuse_save(SNXSCH_FORMAT_SYMBOL_IMAGES).is_err());
}
