//! Timing diagrams in the SVG and PDF export (#3522): drawn above the
//! circuit, after every other drawing, as vector paths with their text as
//! outlines (`crate::timing`, the canvas's own drawing), in the print
//! palette. A diagram whose source does not read prints its last good
//! drawing greyed, or its empty frame when it never drew, and is listed for
//! the export summary; the export is never refused for it (Caner,
//! 2026-12-05). `PdfOptions::include_timing_diagrams` leaves them all out.
//! Rules: `docs/architecture/snxsch-timing-diagram.md`, "Drawing".

use signex_notebook::note::{NoteDrawing, NotePaint, NoteShapeKind};
use signex_types::schematic::SchTimingDiagram;

use super::{SvgElement, SvgPoint, SvgStyle};
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::palette::SchematicPalette;
use crate::timing::{BrokenTiming, FRAME_LINE_EM, TimingPalette, TimingPlacement, draw_timing};

/// Push the timing diagrams of `sheet` in drawing order and answer the ones
/// whose source did not draw.
pub(super) fn push_timing_diagrams(
    out: &mut Vec<SvgElement>,
    sheet: &SheetSnapshot,
    xform: &PageTransform,
    palette: &SchematicPalette,
    opts: &PdfOptions,
) -> Vec<BrokenTiming> {
    if !opts.include_timing_diagrams {
        return Vec::new();
    }
    let print = TimingPalette::print(palette);
    let text_mm = opts.schematic_defaults.placed_text_mm();
    let mut broken = Vec::new();
    for (index, diagram) in sheet.schematic.timing_diagrams().enumerate() {
        let error = match draw_timing(&diagram.source, &print, false, text_mm) {
            Ok(drawn) => {
                push_drawing(out, diagram, &drawn.drawing, xform, palette.paper);
                continue;
            }
            Err(error) => error,
        };
        let greyed = (opts.timing_last_good.get(&sheet.path, diagram.uuid))
            .and_then(|source| draw_timing(source, &print, true, text_mm).ok());
        let head = greyed.as_ref().and_then(|drawn| drawn.head.as_deref());
        broken.push(BrokenTiming {
            sheet: sheet.sheet_name.clone(),
            name: diagram.display_name(index, head),
            error: error.to_string(),
        });
        match greyed {
            Some(drawn) => push_drawing(out, diagram, &drawn.drawing, xform, palette.paper),
            None => out.push(empty_frame(diagram, xform, &print, text_mm)),
        }
    }
    broken
}

/// `drawing` placed as `diagram` sits, one path element per shape. A fill
/// has no opacity of its own in the page elements, so a see-through fill is
/// laid over the paper.
fn push_drawing(
    out: &mut Vec<SvgElement>,
    diagram: &SchTimingDiagram,
    drawing: &NoteDrawing,
    xform: &PageTransform,
    paper: (f32, f32, f32),
) {
    let placed = TimingPlacement::of(diagram, (drawing.width_mm, drawing.height_mm));
    let at = |p: [f64; 2]| {
        let [x, y] = placed.to_sheet(p);
        SvgPoint {
            x: xform.x(x),
            y: xform.px_y(y),
        }
    };
    for shape in &drawing.shapes {
        let commands = super::rich_note::path_commands(&shape.path, at);
        let (rgb, alpha) = match shape.paint {
            NotePaint::Rgba([r, g, b, a]) => (
                (
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                ),
                f32::from(a) / 255.0,
            ),
            NotePaint::Ink => ((0.0, 0.0, 0.0), 1.0),
        };
        let style = match shape.kind {
            NoteShapeKind::Fill { .. } => SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: None,
                fill_rgb: Some(over(rgb, alpha, paper)),
                stroke_width: 0.0,
            },
            NoteShapeKind::Stroke { width_mm } => SvgStyle {
                stroke_alpha: alpha,
                stroke_rgb: Some(rgb),
                fill_rgb: None,
                stroke_width: (width_mm * placed.scale() * xform.mm_to_unit) as f32,
            },
        };
        out.push(SvgElement::Path { commands, style });
    }
}

/// `rgb` laid at `alpha` over `paper`.
fn over(rgb: (f32, f32, f32), alpha: f32, paper: (f32, f32, f32)) -> (f32, f32, f32) {
    let a = alpha.clamp(0.0, 1.0);
    (
        rgb.0 * a + paper.0 * (1.0 - a),
        rgb.1 * a + paper.1 * (1.0 - a),
        rgb.2 * a + paper.2 * (1.0 - a),
    )
}

/// The frame of a diagram that never drew, in `ink4`, at its stored box.
fn empty_frame(
    diagram: &SchTimingDiagram,
    xform: &PageTransform,
    print: &TimingPalette,
    text_mm: f64,
) -> SvgElement {
    let (lo, hi) = diagram.bounds();
    let [r, g, b, _] = print.ink4;
    let style = SvgStyle {
        stroke_alpha: 1.0,
        stroke_rgb: Some((
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
        )),
        fill_rgb: None,
        stroke_width: (FRAME_LINE_EM * text_mm * diagram.scale() * xform.mm_to_unit) as f32,
    };
    let (x1, y1) = (xform.x(lo.x), xform.px_y(lo.y));
    let (x2, y2) = (xform.x(hi.x), xform.px_y(hi.y));
    super::geometry::rect_path(
        x1.min(x2),
        y1.min(y2),
        (x2 - x1).abs(),
        (y2 - y1).abs(),
        style,
    )
}
