//! #3130: the PDF draws a pin's edge marks as the SVG does, since both come
//! from the same element list.

use signex_types::schematic::{LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, Symbol};

use super::tests::sample_ctx;
use super::*;

fn ctx_with_pin(style: PinShapeStyle) -> crate::ExportContext {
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
    let mut ctx = sample_ctx(1);
    let sheet = &mut ctx.sheets[0].schematic;
    sheet.symbols.push(Symbol {
        lib_id: lib.id.clone(),
        position: Point::new(50.0, 50.0),
        ..Symbol::default()
    });
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    ctx
}

/// Number of curve-to (`c`) and line-to (`l`) operators on the page.
fn curve_and_line_ops(style: PinShapeStyle) -> (usize, usize) {
    let opts = PdfOptions {
        generate_nets_info: false,
        ..PdfOptions::default()
    };
    let out = PdfExporter
        .export(&ctx_with_pin(style), &opts)
        .expect("export");
    let text = String::from_utf8_lossy(&out.bytes).into_owned();
    let ends = |op: &str| text.lines().filter(|l| l.ends_with(op)).count();
    (ends(" c"), ends(" l"))
}

#[test]
fn an_inverted_clock_pin_prints_the_bubble_and_the_wedge() {
    let (plain_c, plain_l) = curve_and_line_ops(PinShapeStyle::Plain);
    let (clock_c, clock_l) = curve_and_line_ops(PinShapeStyle::ClockTriangle);
    let (both_c, both_l) = curve_and_line_ops(PinShapeStyle::InvertedClockBubble);
    // The wedge is two strokes; the bubble is four curves.
    assert_eq!((clock_c, clock_l), (plain_c, plain_l + 2));
    assert_eq!((both_c, both_l), (plain_c + 4, plain_l + 2));
}

/// #3229: the hysteresis loop prints as two strokes of three segments.
#[test]
fn a_hysteresis_pin_prints_the_loop() {
    let (plain_c, plain_l) = curve_and_line_ops(PinShapeStyle::Plain);
    for style in [
        PinShapeStyle::Schmitt,
        PinShapeStyle::HysteresisInput,
        PinShapeStyle::HysteresisOutput,
    ] {
        assert_eq!(
            curve_and_line_ops(style),
            (plain_c, plain_l + 6),
            "{style:?}"
        );
    }
}
