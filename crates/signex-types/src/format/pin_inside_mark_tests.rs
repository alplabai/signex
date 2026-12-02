//! A pin's second inside-edge mark (#3229) writes `snxsch/1.9`, for every
//! mark beside every outside style; a sheet without one keeps its bytes and
//! its lower token; a build that reads up to 1.8 opens the sheet read-only.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinInsideMark, PinShapeStyle, Point, Symbol,
};

const STYLES: [PinShapeStyle; 4] = [
    PinShapeStyle::Plain,
    PinShapeStyle::InvertedBubble,
    PinShapeStyle::ClockTriangle,
    PinShapeStyle::InvertedClockBubble,
];

fn body(style: PinShapeStyle, inside_mark: Option<PinInsideMark>) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:ic"}"#).unwrap();
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Input,
            shape_style: style,
            inside_mark,
            position: Point::new(-5.08, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "A".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    lib
}

fn save_with(lib: LibSymbol) -> String {
    let mut sheet = empty_sheet();
    let lib_id = lib.id.clone();
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id,
        body_ref,
        ..Default::default()
    });
    SnxSchematic::new(sheet).write_string().unwrap()
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

/// Every mark beside every outside style: both survive a save and a load,
/// the file says 1.9 and a second save is byte for byte the first.
#[test]
fn every_inside_mark_round_trips_with_every_outside_style() {
    for style in STYLES {
        for mark in PinInsideMark::ALL {
            let text = save_with(body(style, Some(mark)));
            assert!(
                starts_with_token(&text, SNXSCH_FORMAT_PIN_INSIDE_MARKS),
                "{style:?} {mark:?}: {text}"
            );
            let back = SnxSchematic::parse(&text).unwrap();
            assert!(!back.is_from_newer_minor(), "1.9 is this build's own");
            let pin = &back.sheet.lib_symbols.values().next().unwrap().pins[0].pin;
            assert_eq!(pin.shape_style, style, "{mark:?}");
            assert_eq!(pin.inside_mark, Some(mark), "{style:?}");
            assert_eq!(back.write_string().unwrap(), text, "byte for byte");
        }
    }
}

/// An older file, one with no mark, keeps its token and writes no key.
#[test]
fn a_sheet_without_an_inside_mark_keeps_its_token_and_bytes() {
    for style in STYLES {
        let text = save_with(body(style, None));
        assert!(starts_with_token(&text, SNXSCH_FORMAT_V1), "{text}");
        assert!(!text.contains("inside_mark"), "{text}");
        let back = SnxSchematic::parse(&text).unwrap();
        assert_eq!(back.write_string().unwrap(), text, "byte for byte");
    }
}

/// The mark stays beside the old value: a build that does not know the key
/// still finds the outside style, and clearing the last mark goes back to
/// the lower token.
#[test]
fn the_flat_style_stays_readable_and_the_last_mark_lowers_the_token() {
    let text = save_with(body(
        PinShapeStyle::InvertedBubble,
        Some(PinInsideMark::Schmitt),
    ));
    assert!(text.contains("inverted_bubble"), "{text}");
    let mut sheet = SnxSchematic::parse(&text).unwrap().sheet;
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_PIN_INSIDE_MARKS);
    for lib in sheet.lib_symbols.values_mut() {
        for lp in &mut lib.pins {
            lp.pin.inside_mark = None;
        }
    }
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
}

/// The embedding rule picks 1.9 for a sheet holding such a body.
#[test]
fn an_inside_mark_decides_the_embedded_token() {
    let mut sheet = empty_sheet();
    let lib = body(PinShapeStyle::ClockTriangle, Some(PinInsideMark::Schmitt));
    let body_ref = sheet.embed_body(lib).unwrap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::from_u128(1),
        lib_id: "lib:ic".into(),
        body_ref,
        ..Default::default()
    });
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_PIN_INSIDE_MARKS);
}

/// A build that reads up to 1.8 would drop the key on its next save, so it
/// must see 1.9 as a newer minor and refuse to save it.
#[test]
fn a_build_before_1_9_opens_an_inside_mark_read_only() {
    let before = FormatVersion {
        current: SNXSCH_FORMAT_BLANKET_POURS,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            SNXSCH_FORMAT_NO_ERC_RULES,
            SNXSCH_FORMAT_REFINEMENT,
            SNXSCH_FORMAT_BUS_STYLE,
            SNXSCH_FORMAT_CURVES,
            SNXSCH_FORMAT_PROJECT_BODIES,
            SNXSCH_FORMAT_EXPLICIT_NO_FILL,
            SNXSCH_FORMAT_BLANKET_POURS,
        ],
        ..SNXSCH_VERSION
    };
    assert!(before.is_newer_minor(SNXSCH_FORMAT_PIN_INSIDE_MARKS));
    assert!(before.read(Some(SNXSCH_FORMAT_PIN_INSIDE_MARKS)).is_ok());
    assert!(before.refuse_save(SNXSCH_FORMAT_PIN_INSIDE_MARKS).is_err());
}
