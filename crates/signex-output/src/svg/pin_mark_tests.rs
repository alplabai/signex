//! #3130: the SVG export draws a pin's edge marks from the shared lowering,
//! the inside-edge clock and the outside-edge bubble as two glyphs.

use super::*;
use signex_types::schematic::{LibPin, Pin, PinDirection, PinShapeStyle};

/// One 2.54 mm pin of `style` at the origin, pointing right.
fn lib_with_pin(style: PinShapeStyle) -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:Pin" })).expect("lib symbol");
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Input,
            shape_style: style,
            inside_mark: None,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: String::new(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    lib
}

/// The pin's emitted paths, each as (cubic segments, line segments).
fn paths(style: PinShapeStyle) -> Vec<(usize, usize)> {
    let xform = PageTransform {
        mm_to_unit: 1.0,
        translate_x: 0.0,
        translate_y: 0.0,
    };
    let palette = SchematicPalette::classic();
    let mut out = Vec::new();
    push_symbol_lib_graphics(
        &mut out,
        &Symbol::default(),
        Some(&lib_with_pin(style)),
        &xform,
        &palette,
        &SchematicDefaults::BUILT_IN,
        &Default::default(),
    );
    out.iter()
        .filter_map(|e| match e {
            SvgElement::Path { commands, style } => {
                assert_eq!(style.stroke_rgb, Some(palette.pin), "pin colour");
                assert_eq!(style.fill_rgb, None, "marks are not filled");
                let count =
                    |f: fn(&SvgPathCommand) -> bool| commands.iter().filter(|c| f(c)).count();
                Some((
                    count(|c| matches!(c, SvgPathCommand::CubicTo(..))),
                    count(|c| matches!(c, SvgPathCommand::LineTo(..))),
                ))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_plain_pin_emits_its_stub_only() {
    assert_eq!(paths(PinShapeStyle::Plain), vec![(0, 1)]);
}

#[test]
fn a_clock_pin_emits_the_stub_and_the_wedge() {
    assert_eq!(paths(PinShapeStyle::ClockTriangle), vec![(0, 1), (0, 2)]);
}

#[test]
fn an_inverted_pin_emits_the_stub_and_the_bubble() {
    assert_eq!(paths(PinShapeStyle::InvertedBubble), vec![(0, 1), (4, 0)]);
}

/// The inverted clock is two glyphs, the bubble and the wedge, not one.
#[test]
fn an_inverted_clock_pin_emits_the_bubble_and_the_wedge() {
    assert_eq!(
        paths(PinShapeStyle::InvertedClockBubble),
        vec![(0, 1), (4, 0), (0, 2)]
    );
}

/// #3229: the hysteresis loop is two open three-segment strokes after the
/// stub, for each style that carries it.
#[test]
fn a_hysteresis_pin_emits_the_stub_and_the_two_steps() {
    for style in [
        PinShapeStyle::Schmitt,
        PinShapeStyle::HysteresisInput,
        PinShapeStyle::HysteresisOutput,
    ] {
        assert_eq!(paths(style), vec![(0, 1), (0, 3), (0, 3)], "{style:?}");
    }
}
