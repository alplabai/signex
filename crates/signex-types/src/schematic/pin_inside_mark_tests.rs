//! #3229: the shared lowering keeps both marks of a pin whose style and
//! inside mark together hold more than one inside-edge glyph. The canvas, SVG,
//! PDF, selection outline and thumbnails all draw this list.

use super::*;
use crate::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinInsideMark, PinShapeStyle, SchematicDefaults, Symbol,
    SymbolPrimitive, lower_symbol, primitives_bounds,
};

/// A pin at the origin pointing right (tip to body along +x), 2.54 mm long:
/// its body end, and so the body edge, is at x = 2.54.
fn lib_with_pin(style: PinShapeStyle, inside_mark: Option<PinInsideMark>) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(serde_json::json!({ "id": "L:P" })).unwrap();
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Input,
            shape_style: style,
            inside_mark,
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

fn lowered(style: PinShapeStyle, inside_mark: Option<PinInsideMark>) -> Vec<SymbolPrimitive> {
    lower_symbol(
        &lib_with_pin(style, inside_mark),
        &Symbol::default(),
        &SchematicDefaults::BUILT_IN,
    )
}

fn marks(style: PinShapeStyle, inside_mark: Option<PinInsideMark>) -> Vec<PinMark> {
    lowered(style, inside_mark)
        .into_iter()
        .filter_map(|p| match p {
            SymbolPrimitive::PinMark { mark, .. } => Some(mark),
            _ => None,
        })
        .collect()
}

fn min_x(mark: &PinMark) -> f64 {
    let strokes = mark.open_strokes();
    let xs = strokes.iter().flatten().map(|p| p.x);
    xs.fold(f64::INFINITY, f64::min)
}

fn max_x(mark: &PinMark) -> f64 {
    let strokes = mark.open_strokes();
    let xs = strokes.iter().flatten().map(|p| p.x);
    xs.fold(f64::NEG_INFINITY, f64::max)
}

const OUTSIDE_STYLES: [PinShapeStyle; 3] = [
    PinShapeStyle::InvertedBubble,
    PinShapeStyle::ClockTriangle,
    PinShapeStyle::InvertedClockBubble,
];

/// Every inside mark beside every outside style draws the style's own marks
/// and its own: none is dropped.
#[test]
fn every_inside_mark_keeps_the_marks_of_the_style_beside_it() {
    for style in OUTSIDE_STYLES {
        for mark in PinInsideMark::ALL {
            let got = marks(style, Some(mark));
            let count = |keep: fn(&PinMark) -> bool| got.iter().filter(|m| keep(m)).count();
            let bubbles = count(|m| matches!(m, PinMark::Bubble { .. }));
            let wedges = count(|m| matches!(m, PinMark::ClockWedge { .. }));
            let loops = count(|m| matches!(m, PinMark::Hysteresis { .. }));
            let glyphs = count(|m| matches!(m, PinMark::Glyph { strokes } if !strokes.is_empty()));
            let is_schmitt = mark == PinInsideMark::Schmitt;
            let said = format!("{style:?} {mark:?}");
            assert_eq!(bubbles, usize::from(style.has_bubble()), "{said}");
            assert_eq!(wedges, usize::from(style.has_clock()), "{said}");
            assert_eq!(loops, usize::from(is_schmitt), "{said}");
            assert_eq!(glyphs, usize::from(!is_schmitt), "{said}");
        }
    }
}

/// A mark with no outside style beside it still draws.
#[test]
fn an_inside_mark_alone_draws_one_mark() {
    for mark in PinInsideMark::ALL {
        assert_eq!(marks(PinShapeStyle::Plain, Some(mark)).len(), 1, "{mark:?}");
    }
}

/// Clock + Schmitt: the loop starts beyond the wedge's apex, so the two do
/// not overlap.
#[test]
fn a_clock_and_a_schmitt_loop_do_not_overlap() {
    let got = marks(PinShapeStyle::ClockTriangle, Some(PinInsideMark::Schmitt));
    let [
        PinMark::ClockWedge { .. },
        loop_mark @ PinMark::Hysteresis { .. },
    ] = got.as_slice()
    else {
        panic!("a wedge then a loop: {got:?}");
    };
    let apex = 2.54 + PIN_CLOCK_DEPTH_MM;
    assert!(min_x(loop_mark) > apex, "{} vs {apex}", min_x(loop_mark));
}

/// Schmitt + dot: the bubble outside and the loop inside, the loop where a
/// lone Schmitt pin draws it.
#[test]
fn a_schmitt_loop_beside_a_bubble_draws_both() {
    let got = marks(PinShapeStyle::InvertedBubble, Some(PinInsideMark::Schmitt));
    let [PinMark::Bubble { .. }, PinMark::Hysteresis { strokes }] = got.as_slice() else {
        panic!("a bubble then a loop: {got:?}");
    };
    let lone = marks(PinShapeStyle::Schmitt, None);
    let [PinMark::Hysteresis { strokes: lone }] = lone.as_slice() else {
        panic!("one loop: {lone:?}");
    };
    assert_eq!(strokes, lone, "the loop does not move for a bubble");
}

/// A loop from the style and a glyph from the mark stack: the glyph lies
/// beyond the loop, or beyond the wedge.
#[test]
fn a_glyph_sits_beyond_a_loop_or_a_wedge() {
    let got = marks(PinShapeStyle::Schmitt, Some(PinInsideMark::Pi));
    let [
        loop_mark @ PinMark::Hysteresis { .. },
        glyph @ PinMark::Glyph { .. },
    ] = got.as_slice()
    else {
        panic!("a loop then a glyph: {got:?}");
    };
    assert!(min_x(glyph) > max_x(loop_mark));

    let got = marks(PinShapeStyle::ClockTriangle, Some(PinInsideMark::Pi));
    let [
        wedge @ PinMark::ClockWedge { .. },
        glyph @ PinMark::Glyph { .. },
    ] = got.as_slice()
    else {
        panic!("a wedge then a glyph: {got:?}");
    };
    assert!(min_x(glyph) > max_x(wedge));
}

/// A glyph draws inside the body, in a square of `PIN_GLYPH_HALF_MM` about
/// its centre, and the selection outline covers it.
#[test]
fn a_glyph_is_inside_the_body_and_inside_the_symbol_bounds() {
    for mark in PinInsideMark::ALL {
        if mark == PinInsideMark::Schmitt {
            continue;
        }
        let prims = lowered(PinShapeStyle::Plain, Some(mark));
        let bounds = primitives_bounds(&prims).expect("bounds");
        let got = marks(PinShapeStyle::Plain, Some(mark));
        let [glyph @ PinMark::Glyph { .. }] = got.as_slice() else {
            panic!("one glyph: {got:?}");
        };
        assert!(min_x(glyph) >= 2.54, "{mark:?} starts in the body");
        let centre = 2.54 + 0.8;
        assert!(
            max_x(glyph) <= centre + PIN_GLYPH_HALF_MM + 1e-9,
            "{mark:?}"
        );
        for p in glyph.open_strokes().iter().flatten() {
            assert!(p.x <= bounds.max_x && p.x >= bounds.min_x, "{mark:?}");
            assert!(p.y <= bounds.max_y && p.y >= bounds.min_y, "{mark:?}");
        }
    }
}

/// A pin with no inside mark draws what it drew before the field existed.
#[test]
fn no_inside_mark_changes_nothing() {
    assert!(marks(PinShapeStyle::Plain, None).is_empty());
    assert_eq!(marks(PinShapeStyle::Schmitt, None).len(), 1);
    assert_eq!(marks(PinShapeStyle::InvertedClockBubble, None).len(), 2);
}

/// The key is written only when set; a pin from a file without it reads None.
#[test]
fn the_inside_mark_key_is_written_only_when_set() {
    let plain = lib_with_pin(PinShapeStyle::Plain, None).pins.remove(0).pin;
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("inside_mark").is_none(), "{json}");
    let back: Pin = serde_json::from_value(json).unwrap();
    assert_eq!(back.inside_mark, None);

    for mark in PinInsideMark::ALL {
        let pin = lib_with_pin(PinShapeStyle::ClockTriangle, Some(mark))
            .pins
            .remove(0)
            .pin;
        let json = serde_json::to_value(&pin).unwrap();
        let back: Pin = serde_json::from_value(json).unwrap();
        assert_eq!(back, pin, "{mark:?}");
    }
}
