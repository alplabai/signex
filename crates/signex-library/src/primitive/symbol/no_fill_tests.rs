//! #2511: a graphic marked No fill writes `unfilled = true` under
//! `snxsym/v5`; a file without one keeps its token and its bytes.

use super::*;

fn rect(fill: Option<[u8; 4]>, unfilled: bool) -> SymbolGraphic {
    SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [-2.5, -2.5],
            to: [2.5, 2.5],
        },
        stroke_width: 0.15,
        part_number: 0,
        fill,
        unfilled,
    }
}

fn file_with(graphic: SymbolGraphic) -> SymbolFile {
    let mut s = Symbol::empty("BOX");
    s.graphics.push(graphic);
    SymbolFile::from_symbol(s)
}

#[test]
fn an_explicit_no_fill_writes_v5_and_round_trips_byte_for_byte() {
    let text = file_with(rect(None, true)).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v5\""), "{text}");
    assert!(text.contains("unfilled = true"), "{text}");
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert!(back.symbols[0].graphics[0].unfilled);
    assert_eq!(back.symbols[0].graphics[0].fill, None);
    assert_eq!(back.to_toml_string().expect("re-save"), text);
}

#[test]
fn a_file_without_no_fill_keeps_its_token_and_writes_no_key() {
    for graphic in [rect(None, false), rect(Some([220, 60, 60, 255]), false)] {
        let text = file_with(graphic).to_toml_string().expect("save");
        assert!(text.contains("format = \"snxsym/v1\""), "{text}");
        assert!(!text.contains("unfilled"), "{text}");
        let back = SymbolFile::from_toml_str(&text).expect("load");
        assert_eq!(back.to_toml_string().expect("re-save"), text);
    }
}

#[test]
fn clearing_the_last_no_fill_lowers_the_token() {
    let mut file = file_with(rect(None, true));
    file.symbols[0].graphics[0].unfilled = false;
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v1\""), "{text}");
}

/// A build that reads up to v4 refuses a v5 file by name rather than
/// opening it and filling the shape.
#[test]
fn a_build_before_v5_refuses_the_file_by_name() {
    let before = FormatVersion {
        current: SYMBOL_FILE_FORMAT_TOKEN_V4,
        readable: &[
            SYMBOL_FILE_FORMAT_TOKEN,
            SYMBOL_FILE_FORMAT_TOKEN_V2,
            SYMBOL_FILE_FORMAT_TOKEN_V3,
            SYMBOL_FILE_FORMAT_TOKEN_V4,
        ],
        ..SYMBOL_FILE_VERSION
    };
    let error = before
        .read(Some(SYMBOL_FILE_FORMAT_TOKEN_V5))
        .expect_err("v5 is newer");
    assert!(error.to_string().contains("snxsym/v5"), "{error}");
}
