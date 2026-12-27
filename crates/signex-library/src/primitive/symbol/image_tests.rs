//! #4367: a picture in a library symbol writes `snxsym/v6` and round-trips
//! byte for byte; a file without one keeps its token and its bytes, and a
//! build that reads up to v5 refuses a v6 file by name.

use super::*;
use signex_types::image_asset::ImageFormat;
use signex_types::schematic::{Point, SchImage};

const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn picture() -> SymbolGraphic {
    let mut image = SchImage::new(
        uuid::Uuid::from_u128(0x4367),
        Point::new(-2.5, -1.25),
        (5.0, 2.5),
        symbol_picture_path(HASH, ImageFormat::Png),
        HASH.into(),
    );
    image.source_px = Some([200, 100]);
    image.border = true;
    image.opacity = 80;
    SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Image(image),
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: true,
    }
}

fn outline() -> SymbolGraphic {
    SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [-2.5, -2.5],
            to: [2.5, 2.5],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: true,
    }
}

fn file_with(graphics: Vec<SymbolGraphic>) -> SymbolFile {
    let mut s = Symbol::empty("LOGO");
    s.graphics = graphics;
    SymbolFile::from_symbol(s)
}

#[test]
fn a_picture_writes_v6_and_round_trips_byte_for_byte() {
    let file = file_with(vec![outline(), picture()]);
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v6\""), "{text}");
    assert!(text.contains("kind = \"image\""), "{text}");
    assert!(
        text.contains(&format!("file = \"assets/images/{HASH}.png\"")),
        "{text}"
    );
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert_eq!(back.symbols[0].graphics, file.symbols[0].graphics);
    assert_eq!(back.to_toml_string().expect("re-save"), text);
}

/// The v5 content without a picture keeps `snxsym/v5` and its bytes.
#[test]
fn a_file_without_a_picture_keeps_its_token_and_bytes() {
    let text = file_with(vec![outline()]).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v5\""), "{text}");
    assert!(!text.contains("image"), "{text}");
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert_eq!(back.to_toml_string().expect("re-save"), text);
}

#[test]
fn removing_the_last_picture_lowers_the_token() {
    let mut file = file_with(vec![outline(), picture()]);
    file.symbols[0].graphics.pop();
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v5\""), "{text}");
}

/// A placed body carries the picture with the same fields.
#[test]
fn the_placed_body_carries_the_picture() {
    let file = file_with(vec![outline(), picture()]);
    let body = file.symbols[0].to_lib_symbol("lib:logo");
    let graphic = picture();
    let SymbolGraphicKind::Image(want) = &graphic.kind else {
        unreachable!("the picture is an image");
    };
    assert_eq!(body.images().collect::<Vec<_>>(), vec![want]);
    assert!(body.has_images());
}

/// A build that reads up to v5 refuses a v6 file by name rather than
/// opening it and dropping the picture.
#[test]
fn a_build_before_v6_refuses_the_file_by_name() {
    let before = FormatVersion {
        current: SYMBOL_FILE_FORMAT_TOKEN_V5,
        readable: &[
            SYMBOL_FILE_FORMAT_TOKEN,
            SYMBOL_FILE_FORMAT_TOKEN_V2,
            SYMBOL_FILE_FORMAT_TOKEN_V3,
            SYMBOL_FILE_FORMAT_TOKEN_V4,
            SYMBOL_FILE_FORMAT_TOKEN_V5,
        ],
        ..SYMBOL_FILE_VERSION
    };
    let error = before
        .read(Some(image::SYMBOL_FILE_FORMAT_TOKEN_V6))
        .expect_err("v6 is newer");
    assert!(error.to_string().contains("snxsym/v6"), "{error}");
}

#[test]
fn a_picture_is_stored_under_its_content_hash() {
    assert_eq!(
        symbol_picture_path("ab12", ImageFormat::Svg),
        "assets/images/ab12.svg"
    );
    assert_eq!(
        symbol_picture_path("ab12", ImageFormat::Jpeg),
        "assets/images/ab12.jpg"
    );
}
