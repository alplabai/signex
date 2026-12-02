//! #3130: the shared lowering draws a pin's inside-edge and outside-edge
//! marks as two glyphs. The canvas, SVG and PDF all draw this list.

use super::*;
use crate::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, SchematicDefaults, Symbol, SymbolPrimitive, lower_symbol,
};

/// A pin at the origin pointing right (tip to body along +x), 2.54 mm long.
fn lib_with_pin(style: PinShapeStyle) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(serde_json::json!({ "id": "L:P" })).unwrap();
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

fn lowered(style: PinShapeStyle) -> Vec<SymbolPrimitive> {
    lower_symbol(
        &lib_with_pin(style),
        &Symbol::default(),
        &SchematicDefaults::BUILT_IN,
    )
}

fn marks(style: PinShapeStyle) -> Vec<PinMark> {
    lowered(style)
        .into_iter()
        .filter_map(|p| match p {
            SymbolPrimitive::PinMark { mark, .. } => Some(mark),
            _ => None,
        })
        .collect()
}

fn stub_body(style: PinShapeStyle) -> Point {
    lowered(style)
        .into_iter()
        .find_map(|p| match p {
            SymbolPrimitive::Pin { body, .. } => Some(body),
            _ => None,
        })
        .expect("a pin stub")
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn a_plain_pin_draws_no_mark() {
    assert!(marks(PinShapeStyle::Plain).is_empty());
    assert!(close(
        stub_body(PinShapeStyle::Plain),
        Point::new(2.54, 0.0)
    ));
}

#[test]
fn a_clock_pin_draws_one_wedge_inside_the_body() {
    let got = marks(PinShapeStyle::ClockTriangle);
    let [
        PinMark::ClockWedge {
            points: [a, apex, b],
        },
    ] = got.as_slice()
    else {
        panic!("one clock wedge: {got:?}");
    };
    // The base sits on the body edge across the pin, the apex inside it.
    assert!(
        close(*a, Point::new(2.54, -PIN_CLOCK_HALF_WIDTH_MM)),
        "{a:?}"
    );
    assert!(
        close(*b, Point::new(2.54, PIN_CLOCK_HALF_WIDTH_MM)),
        "{b:?}"
    );
    assert!(
        close(*apex, Point::new(2.54 + PIN_CLOCK_DEPTH_MM, 0.0)),
        "{apex:?}"
    );
    // No bubble, so the stub runs to the body.
    assert!(close(
        stub_body(PinShapeStyle::ClockTriangle),
        Point::new(2.54, 0.0)
    ));
}

#[test]
fn an_inverted_pin_draws_one_bubble_outside_the_body() {
    let got = marks(PinShapeStyle::InvertedBubble);
    let [PinMark::Bubble { center, radius }] = got.as_slice() else {
        panic!("one bubble: {got:?}");
    };
    assert_eq!(*radius, PIN_BUBBLE_RADIUS_MM);
    assert!(close(*center, Point::new(2.54 - PIN_BUBBLE_RADIUS_MM, 0.0)));
    // The stub stops at the bubble instead of running through it.
    assert!(close(
        stub_body(PinShapeStyle::InvertedBubble),
        Point::new(2.54 - 2.0 * PIN_BUBBLE_RADIUS_MM, 0.0)
    ));
}

/// The inverted clock (a dot plus a clock) draws two glyphs, not one
/// combined glyph: the bubble outside the edge and the wedge inside it.
#[test]
fn an_inverted_clock_pin_draws_the_bubble_and_the_wedge() {
    let got = marks(PinShapeStyle::InvertedClockBubble);
    let [
        PinMark::Bubble { center, .. },
        PinMark::ClockWedge { points },
    ] = got.as_slice()
    else {
        panic!("a bubble and a wedge: {got:?}");
    };
    assert!(center.x < 2.54, "bubble outside the body: {center:?}");
    assert!(points[1].x > 2.54, "wedge inside the body: {points:?}");
}

/// The marks turn with the placed symbol, like the stub.
#[test]
fn the_marks_follow_a_rotated_symbol() {
    let sym = Symbol {
        rotation: 90.0,
        ..Symbol::default()
    };
    let lib = lib_with_pin(PinShapeStyle::ClockTriangle);
    let lowered = lower_symbol(&lib, &sym, &SchematicDefaults::BUILT_IN);
    let t = SymbolTransform::from_symbol(&sym);
    let want = t.apply(Point::new(2.54 + PIN_CLOCK_DEPTH_MM, 0.0));
    let apex = lowered
        .iter()
        .find_map(|p| match p {
            SymbolPrimitive::PinMark {
                mark: PinMark::ClockWedge { points },
                ..
            } => Some(points[1]),
            _ => None,
        })
        .expect("a wedge");
    assert!(close(apex, want), "{apex:?} vs {want:?}");
}

/// #3229: every hysteresis style draws one loop inside the body: two steps
/// from low at the near end to high at the far end, no bubble, the stub
/// running to the body.
#[test]
fn a_hysteresis_pin_draws_one_loop_inside_the_body() {
    for style in [
        PinShapeStyle::Schmitt,
        PinShapeStyle::HysteresisInput,
        PinShapeStyle::HysteresisOutput,
    ] {
        let got = marks(style);
        let [PinMark::Hysteresis { strokes }] = got.as_slice() else {
            panic!("one loop for {style:?}: {got:?}");
        };
        for [start, low, high, end] in strokes {
            assert!(
                [start, low, high, end].iter().all(|p| p.x > 2.54),
                "inside the body"
            );
            assert!((start.y - low.y).abs() < 1e-9, "low until the step");
            assert!((low.x - high.x).abs() < 1e-9, "a vertical step");
            // World space is Y-down, so a step up the page lowers y.
            assert!(high.y < low.y, "the step rises");
            assert!((high.y - end.y).abs() < 1e-9, "high at the end");
        }
        assert!(
            (strokes[0][1].x - strokes[1][1].x).abs() > 0.1,
            "the steps are offset"
        );
        assert!(close(stub_body(style), Point::new(2.54, 0.0)));
    }
}

/// The loop turns with the placed symbol, like the stub.
#[test]
fn the_hysteresis_loop_follows_a_rotated_symbol() {
    let sym = Symbol {
        rotation: 90.0,
        ..Symbol::default()
    };
    let lib = lib_with_pin(PinShapeStyle::Schmitt);
    let lowered = lower_symbol(&lib, &sym, &SchematicDefaults::BUILT_IN);
    let t = SymbolTransform::from_symbol(&sym);
    let want = t.apply(Point::new(2.54 + 0.2, -PIN_HYSTERESIS_HALF_HEIGHT_MM));
    let start = lowered
        .iter()
        .find_map(|p| match p {
            SymbolPrimitive::PinMark {
                mark: PinMark::Hysteresis { strokes },
                ..
            } => Some(strokes[0][0]),
            _ => None,
        })
        .expect("a loop");
    assert!(close(start, want), "{start:?} vs {want:?}");
}

/// A hidden pin draws no marks.
#[test]
fn a_hidden_pin_draws_no_mark() {
    let mut lib = lib_with_pin(PinShapeStyle::InvertedClockBubble);
    lib.pins[0].pin.visible = false;
    let lowered = lower_symbol(&lib, &Symbol::default(), &SchematicDefaults::BUILT_IN);
    assert!(lowered.is_empty(), "{lowered:?}");
}
