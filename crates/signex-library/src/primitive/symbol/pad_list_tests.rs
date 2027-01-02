//! #4424: a pin that lists several pads writes `snxsym/v8` and round-trips
//! as written, byte for byte; a file without one keeps its token and bytes;
//! a build that reads up to v7 refuses a v8 file by name; the placed body
//! keeps the list.

use super::*;

fn file_with(numbers: &[&str]) -> SymbolFile {
    let mut s = Symbol::empty("REG");
    for (i, number) in numbers.iter().enumerate() {
        let mut pin = SymbolPin::new(*number, format!("P{i}"));
        pin.position = [0.0, i as f64 * 2.54];
        s.pins.push(pin);
    }
    SymbolFile::from_symbol(s)
}

#[test]
fn a_pad_list_writes_v8_and_round_trips_as_written() {
    for list in ["1,10", "A6, B6", "D4,D5,D6,E6,F5,F6"] {
        let file = file_with(&["3", list]);
        let text = file.to_toml_string().expect("save");
        assert!(text.contains("format = \"snxsym/v8\""), "{list}: {text}");
        let back = SymbolFile::from_toml_str(&text).expect("load");
        assert_eq!(back.symbols[0].pins[1].number, list);
        assert_eq!(back.symbols[0].pins, file.symbols[0].pins);
        assert_eq!(back.to_toml_string().expect("re-save"), text, "{list}");
    }
}

/// Pins that each stand for one pad keep `snxsym/v1` and their bytes.
#[test]
fn a_file_without_a_pad_list_keeps_its_token_and_bytes() {
    let text = file_with(&["1", "2", "1,"]).to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v1\""), "{text}");
    let back = SymbolFile::from_toml_str(&text).expect("load");
    assert_eq!(back.to_toml_string().expect("re-save"), text);
}

#[test]
fn renumbering_the_last_list_to_one_pad_lowers_the_token() {
    let mut file = file_with(&["1,10"]);
    file.symbols[0].pins[0].number = "1".into();
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v1\""), "{text}");
}

/// With a v7 text family in the file a pad list still writes v8;
/// renumbering the pin to one pad writes v7 again, byte for byte the save of
/// the same file that never had the list.
#[test]
fn a_pad_list_sits_on_the_newest_token_and_falls_back_to_it() {
    let mut plain = file_with(&["3", "1"]);
    plain.symbols[0].graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Text {
            position: [0.0, 0.0],
            content: "VREF".into(),
            size: 1.27,
            font_family: Some("Roboto".into()),
        },
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: false,
    });
    let mut listed = plain.clone();
    listed.symbols[0].pins[1].number = "1,10".into();
    let text = listed.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v8\""), "{text}");

    let mut back = SymbolFile::from_toml_str(&text).expect("load");
    back.symbols[0].pins[1].number = "1".into();
    let lowered = back.to_toml_string().expect("re-save");
    assert!(lowered.contains("format = \"snxsym/v7\""), "{lowered}");
    assert_eq!(
        lowered,
        plain.to_toml_string().expect("save"),
        "byte for byte"
    );
}

/// A build that reads up to v7 refuses a v8 file by name rather than
/// opening it and netlisting the list as one pad.
#[test]
fn a_build_before_v8_refuses_the_file_by_name() {
    let before = FormatVersion {
        current: SYMBOL_FILE_FORMAT_TOKEN_V7,
        readable: &[
            SYMBOL_FILE_FORMAT_TOKEN,
            SYMBOL_FILE_FORMAT_TOKEN_V2,
            SYMBOL_FILE_FORMAT_TOKEN_V3,
            SYMBOL_FILE_FORMAT_TOKEN_V4,
            SYMBOL_FILE_FORMAT_TOKEN_V5,
            image::SYMBOL_FILE_FORMAT_TOKEN_V6,
            SYMBOL_FILE_FORMAT_TOKEN_V7,
        ],
        ..SYMBOL_FILE_VERSION
    };
    let error = before
        .read(Some(pad_list::SYMBOL_FILE_FORMAT_TOKEN_V8))
        .expect_err("v8 is newer");
    assert!(error.to_string().contains("snxsym/v8"), "{error}");
}

/// The placed body keeps the list as written, so the sheet draws it and the
/// netlist makes a terminal per pad.
#[test]
fn the_placed_body_keeps_the_list() {
    let body = file_with(&["A6, B6"]).symbols[0].to_lib_symbol("lib:reg");
    assert_eq!(body.pins[0].pin.number, "A6, B6");
    assert_eq!(body.pins[0].pin.pads(), vec!["A6", "B6"]);
    assert!(body.has_pin_pad_lists());
}
