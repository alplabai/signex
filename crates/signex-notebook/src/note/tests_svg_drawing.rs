//! #3522: a timing diagram's SVG lowered to the paths every drawer draws:
//! text as DejaVu Sans Mono outlines at the renderer's own advance, dashes
//! cut, units, and every bundled template lowering (plan R3).

use super::*;

const ADVANCE_EM: f64 = 1233.0 / 2048.0;

fn svg(body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"40\" \
         viewBox=\"0 0 200 40\">{body}</svg>"
    )
}

/// The x centre of every closed contour of the fill shapes, sorted.
fn contour_centres(drawing: &NoteDrawing) -> Vec<f64> {
    let mut centres: Vec<f64> = drawing
        .shapes
        .iter()
        .filter(|s| matches!(s.kind, NoteShapeKind::Fill { .. }))
        .flat_map(NoteShape::contours)
        .map(|contour| {
            let xs = contour.iter().map(|p| p[0]);
            let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            (lo + hi) / 2.0
        })
        .collect();
    centres.sort_by(f64::total_cmp);
    centres
}

#[test]
fn text_becomes_glyph_outlines_at_the_monospace_advance() {
    let text = svg(
        "<text x=\"10\" y=\"30\" font-family=\"DejaVu Sans Mono, Menlo, Consolas, monospace\" \
         font-size=\"20\" fill=\"#102030\">||||||||||</text>",
    );
    let drawing = svg_drawing(&text, 0.1).expect("it lowers");
    assert!(!drawing.shapes.is_empty(), "the text is drawn");
    for shape in &drawing.shapes {
        assert!(
            matches!(shape.kind, NoteShapeKind::Fill { .. }),
            "{shape:?}"
        );
        assert_eq!(shape.paint, NotePaint::Rgba([0x10, 0x20, 0x30, 255]));
    }
    let centres = contour_centres(&drawing);
    assert_eq!(centres.len(), 10, "one outline per bar: {centres:?}");
    let span = centres[9] - centres[0];
    let expected = 9.0 * ADVANCE_EM * 20.0 * 0.1;
    assert!((span - expected).abs() < 1e-3, "{span} vs {expected}");
}

#[test]
fn a_generic_monospace_family_is_dejavu_sans_mono_too() {
    let named =
        svg("<text x=\"10\" y=\"30\" font-family=\"DejaVu Sans Mono\" font-size=\"20\">Ag</text>");
    let generic =
        svg("<text x=\"10\" y=\"30\" font-family=\"monospace\" font-size=\"20\">Ag</text>");
    let named = svg_drawing(&named, 0.1).expect("it lowers");
    let generic = svg_drawing(&generic, 0.1).expect("it lowers");
    assert!(!named.shapes.is_empty());
    assert_eq!(named, generic, "no other face is ever picked");
}

#[test]
fn a_dashed_stroke_is_cut_into_its_dashes() {
    let line = svg(
        "<g transform=\"translate(0 10)\"><path d=\"M0 0 H100\" fill=\"none\" stroke=\"#ff0000\" \
         stroke-width=\"2\" stroke-dasharray=\"20 10\"/></g>",
    );
    let drawing = svg_drawing(&line, 0.1).expect("it lowers");
    let [shape] = drawing.shapes.as_slice() else {
        panic!("one stroke: {:?}", drawing.shapes);
    };
    assert_eq!(shape.kind, NoteShapeKind::Stroke { width_mm: 0.2 });
    assert_eq!(shape.paint, NotePaint::Rgba([255, 0, 0, 255]));
    let dashes: Vec<[f64; 2]> = shape
        .path
        .iter()
        .filter_map(|op| match op {
            NotePathOp::Move(p) => Some(*p),
            _ => None,
        })
        .collect();
    let xs: Vec<f64> = dashes.iter().map(|p| (p[0] * 1e6).round() / 1e6).collect();
    assert_eq!(xs, [0.0, 3.0, 6.0, 9.0], "dashes start every 3 mm");
    assert!(
        dashes.iter().all(|p| (p[1] - 1.0).abs() < 1e-9),
        "y = 10 units"
    );
}

#[test]
fn the_unit_scales_every_point_and_the_size() {
    let body = svg("<rect x=\"10\" y=\"5\" width=\"20\" height=\"10\" fill=\"#000\"/>");
    let at_one = svg_drawing(&body, 0.1).expect("it lowers");
    let at_two = svg_drawing(&body, 0.2).expect("it lowers");
    assert!((at_one.width_mm - 20.0).abs() < 1e-9 && (at_one.height_mm - 4.0).abs() < 1e-9);
    assert!((at_two.width_mm - 2.0 * at_one.width_mm).abs() < 1e-9);
    let bounds = |d: &NoteDrawing| d.shapes[0].bounds().expect("a box");
    let (one, two) = (bounds(&at_one), bounds(&at_two));
    for (a, b) in one.iter().zip(&two) {
        assert!((b - 2.0 * a).abs() < 1e-6, "{one:?} {two:?}");
    }
    assert!((one[0] - 1.0).abs() < 1e-6 && (one[3] - 1.5).abs() < 1e-6);
}

#[test]
fn a_closed_stroke_keeps_its_closing_edge() {
    let body =
        svg("<rect x=\"0\" y=\"0\" width=\"10\" height=\"10\" fill=\"none\" stroke=\"#000\"/>");
    let drawing = svg_drawing(&body, 1.0).expect("it lowers");
    let contours = drawing.shapes[0].contours();
    let outline = &contours[0];
    assert_eq!(outline.first(), outline.last(), "the fourth side is drawn");
}

#[test]
fn not_an_svg_is_an_error() {
    assert!(matches!(
        svg_drawing("{ \"signal\": [] }", 0.1),
        Err(SvgDrawError::Unreadable(_))
    ));
    assert_eq!(
        svg_drawing(&svg(""), 0.0),
        Err(SvgDrawError::NoSize),
        "a unit of zero draws nothing"
    );
}

/// Every bundled template renders and lowers, with its text and lines
/// inside the drawing (plan R3: markers, `<use>`, `xml:space`).
#[test]
fn every_template_lowers_inside_its_box() {
    let theme = signex_wavedrom::Theme::light();
    let options = signex_wavedrom::RenderOptions::default();
    for template in signex_wavedrom::templates() {
        let rendered = signex_wavedrom::render(template.source, &theme, &options)
            .unwrap_or_else(|e| panic!("{}: {e}", template.id));
        let drawing =
            svg_drawing(&rendered.svg, 0.1).unwrap_or_else(|e| panic!("{}: {e}", template.id));
        assert!(drawing.shapes.len() > 3, "{}: drawn", template.id);
        let has_fill = drawing
            .shapes
            .iter()
            .any(|s| matches!(s.kind, NoteShapeKind::Fill { .. }));
        assert!(has_fill, "{}: text or fills", template.id);
        let slack = 2.0;
        for shape in &drawing.shapes {
            let Some([x0, y0, x1, y1]) = shape.bounds() else {
                continue;
            };
            assert!(
                x0 >= -slack
                    && y0 >= -slack
                    && x1 <= drawing.width_mm + slack
                    && y1 <= drawing.height_mm + slack,
                "{}: {:?} outside {} x {}",
                template.id,
                [x0, y0, x1, y1],
                drawing.width_mm,
                drawing.height_mm
            );
        }
    }
}
