//! #3130: the schematic canvas draws a pin's edge marks from the shared
//! lowering, both edges as two glyphs in the pin colour.

use super::*;
use signex_types::schematic::{LibPin, Pin, PinDirection, PinShapeStyle};

/// A sheet with one placed symbol carrying one 2.54 mm pin of `style`.
fn sheet_with_pin(style: PinShapeStyle) -> (SchematicSheet, Symbol) {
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
    let symbol = Symbol {
        lib_id: lib.id.clone(),
        ..Symbol::default()
    };
    let mut sheet = SchematicSheet::default();
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols.push(symbol.clone());
    (sheet, symbol)
}

/// What the canvas sink receives for the symbol: (wires, polygons).
fn drawn(style: PinShapeStyle) -> (Vec<WireInput>, Vec<PolygonInput>) {
    let (sheet, sym) = sheet_with_pin(style);
    let primitives = lower_placed_symbol(sheet.body_of(&sym), &sym, &SchematicDefaults::BUILT_IN);
    let body = Color::from_rgb(0.1, 0.1, 0.1);
    let style = SymbolStyle {
        id: 0,
        stroke: body,
        fill: body,
        pin: Color::from_rgb(1.0, 0.0, 0.0),
        missing: body,
        scale: 1.0,
        family: None,
        defaults: SchematicDefaults::BUILT_IN,
    };
    let (mut wires, mut arcs, mut polygons, mut texts) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut sink = SymbolSink {
        wires: &mut wires,
        arcs: &mut arcs,
        polygons: &mut polygons,
        texts: &mut texts,
    };
    push_primitives(&primitives, &style, &mut sink);
    (wires, polygons)
}

const PIN_RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

#[test]
fn a_plain_pin_draws_its_stub_only() {
    let (wires, polygons) = drawn(PinShapeStyle::Plain);
    assert_eq!(wires.len(), 1, "the stub");
    assert!(polygons.is_empty());
}

#[test]
fn a_clock_pin_draws_the_stub_and_the_two_wedge_strokes() {
    let (wires, polygons) = drawn(PinShapeStyle::ClockTriangle);
    assert_eq!(wires.len(), 3, "stub and two wedge strokes: {wires:?}");
    assert!(wires.iter().all(|w| w.explicit_color == Some(PIN_RED)));
    assert!(polygons.is_empty(), "no bubble");
}

/// The inverted clock is two glyphs: a hollow bubble and the wedge.
#[test]
fn an_inverted_clock_pin_draws_the_bubble_and_the_wedge() {
    let (wires, polygons) = drawn(PinShapeStyle::InvertedClockBubble);
    assert_eq!(wires.len(), 3, "stub and two wedge strokes: {wires:?}");
    assert_eq!(polygons.len(), 1, "the bubble");
    assert_eq!(polygons[0].fill_color, [0.0; 4], "a hollow bubble");
    assert_eq!(polygons[0].stroke_color, Some(PIN_RED));
}

#[test]
fn an_inverted_pin_draws_the_bubble_only() {
    let (wires, polygons) = drawn(PinShapeStyle::InvertedBubble);
    assert_eq!(wires.len(), 1, "the stub");
    assert_eq!(polygons.len(), 1, "the bubble");
}

/// #3229: the hysteresis loop is two three-segment strokes in the pin
/// colour, for each of the three styles that carry it.
#[test]
fn a_hysteresis_pin_draws_the_stub_and_the_loop() {
    for style in [
        PinShapeStyle::Schmitt,
        PinShapeStyle::HysteresisInput,
        PinShapeStyle::HysteresisOutput,
    ] {
        let (wires, polygons) = drawn(style);
        assert_eq!(wires.len(), 7, "stub and two steps of 3: {style:?}");
        assert!(wires.iter().all(|w| w.explicit_color == Some(PIN_RED)));
        assert!(polygons.is_empty(), "no bubble");
    }
}
