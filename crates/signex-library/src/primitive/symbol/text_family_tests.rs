//! #4401: a body text with its own font family writes `font_family` under
//! `snxsym/v7`; a file without one keeps its token and its bytes.

use super::*;

fn file_with(font_family: Option<&str>) -> SymbolFile {
    let mut s = Symbol::empty("NOTE");
    s.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Text {
            position: [0.0, 0.0],
            content: "VREF".into(),
            size: 1.27,
            font_family: font_family.map(str::to_owned),
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    SymbolFile::from_symbol(s)
}

#[test]
fn a_text_family_writes_v7_and_round_trips_byte_for_byte() {
    let text = file_with(Some("Roboto")).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v7\""), "{text}");
    assert!(text.contains("font_family = \"Roboto\""), "{text}");
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert_eq!(
        back.symbols[0].graphics[0].kind,
        file_with(Some("Roboto")).symbols[0].graphics[0].kind
    );
    assert_eq!(back.to_toml_string().expect("re-save"), text);
}

#[test]
fn a_text_without_a_family_keeps_its_token_and_writes_no_key() {
    let text = file_with(None).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v1\""), "{text}");
    assert!(!text.contains("font_family"), "{text}");
}

#[test]
fn the_family_reaches_the_placed_body() {
    let file = file_with(Some("Roboto"));
    let lib = file.symbols[0].to_lib_symbol("lib:note");
    let family = lib.graphics.iter().find_map(|g| match &g.graphic {
        signex_types::schematic::Graphic::Text { font_family, .. } => font_family.clone(),
        _ => None,
    });
    assert_eq!(family.as_deref(), Some("Roboto"));
}

/// A file with a text family and a picture writes v7, the family's token,
/// which a v6 build refuses; the family and the picture both come back.
#[test]
fn a_text_family_beside_a_picture_writes_v7() {
    use signex_types::image_asset::ImageFormat;
    use signex_types::schematic::{Point, SchImage};
    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let mut file = file_with(Some("Roboto"));
    let image = SchImage::new(
        uuid::Uuid::from_u128(0x4401),
        Point::new(0.0, 0.0),
        (2.0, 1.0),
        symbol_picture_path(HASH, ImageFormat::Png),
        HASH.into(),
    );
    file.symbols[0].graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Image(image),
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: true,
    });
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v7\""), "{text}");
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert_eq!(back.symbols[0].graphics, file.symbols[0].graphics);
}
