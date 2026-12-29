//! #4401: a body text with its own font family writes `font_family` under
//! `snxsym/v6`; a file without one keeps its token and its bytes.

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
fn a_text_family_writes_v6_and_round_trips_byte_for_byte() {
    let text = file_with(Some("Roboto")).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v6\""), "{text}");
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
