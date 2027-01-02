//! #4424: a pin designator that lists several pads, and the drawn number that
//! shows the list as written.

use super::*;
use crate::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinLabelKind, PinShapeStyle, Point, Symbol,
    lower_pin_labels,
};

fn pin(number: &str) -> Pin {
    Pin {
        direction: PinDirection::Passive,
        shape_style: PinShapeStyle::Plain,
        inside_mark: None,
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        length: 2.54,
        name: String::new(),
        number: number.into(),
        visible: true,
        name_visible: true,
        number_visible: true,
    }
}

#[test]
fn a_list_splits_at_commas_trims_and_drops_empty_and_repeated_parts() {
    assert_eq!(pad_list("1,10"), Some(vec!["1", "10"]));
    assert_eq!(pad_list("A6, B6"), Some(vec!["A6", "B6"]));
    assert_eq!(
        pad_list("D4,D5,D6,E6,F5,F6"),
        Some(vec!["D4", "D5", "D6", "E6", "F5", "F6"])
    );
    assert_eq!(pad_list("1, ,1,SCREW,"), Some(vec!["1", "SCREW"]));
}

#[test]
fn a_single_pad_is_no_list_and_keeps_its_text() {
    for one in ["1", " 7 ", "1,", ",1", "1,1", "", "A6 B6", "1;10"] {
        assert_eq!(pad_list(one), None, "{one:?}");
        assert_eq!(designator_pads(one), vec![one], "{one:?}");
    }
}

#[test]
fn a_pin_lists_its_pads_and_a_body_with_one_needs_the_new_token() {
    let listed = pin("1, 10");
    assert!(listed.has_pad_list());
    assert_eq!(listed.pads(), vec!["1", "10"]);
    let plain = pin("3");
    assert!(!plain.has_pad_list());
    assert_eq!(plain.pads(), vec!["3"]);

    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"L:P"}"#).unwrap();
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: plain,
    });
    assert!(!lib.has_pin_pad_lists());
    lib.pins[0].pin = listed;
    assert!(lib.has_pin_pad_lists());
}

/// The drawn number is the designator as written, spaces and all.
#[test]
fn the_drawn_number_shows_the_list_as_written() {
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"L:P"}"#).unwrap();
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: pin("A6, B6"),
    });
    let labels = lower_pin_labels(&lib, &Symbol::default());
    let number = labels
        .iter()
        .find(|l| l.kind == PinLabelKind::Number)
        .expect("the pin number is drawn");
    assert_eq!(number.text, "A6, B6");
}
