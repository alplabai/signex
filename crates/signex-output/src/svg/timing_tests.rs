//! #3522: timing diagrams in the SVG page model and the PDF: drawn above
//! the circuit in their own layer, left out when the include switch is off,
//! and a broken one printed greyed and listed for the export summary.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SchematicSheet, Wire};
use uuid::Uuid;

use super::*;
use crate::pdf::PdfOptions;
use crate::pdf::optional_content::PdfLayer;
use crate::timing::{TimingPalette, mix, opaque};
use crate::{Exporter, PdfExporter, SheetSnapshot};

const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
const BROKEN: &str = r#"{ "signal": [ { "name" } ] }"#;
const DIAGRAM: Uuid = Uuid::from_u128(0x3522);
/// The file `snapshot`'s sheet is read from.
const SHEET: &str = "timing.snxsch";

/// A sheet with a wire under a timing diagram of `source`, listed first so
/// file order alone would draw it under the wire.
fn snapshot(source: &str) -> SheetSnapshot {
    let mut sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    sheet
        .drawings
        .push(SchDrawing::TimingDiagram(SchTimingDiagram::new(
            DIAGRAM,
            Point::new(40.0, 40.0),
            source.to_string(),
            [40.0, 10.0],
        )));
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(1),
        start: Point::new(30.0, 45.0),
        end: Point::new(90.0, 45.0),
        ..Default::default()
    });
    SheetSnapshot {
        path: PathBuf::from(SHEET),
        schematic: sheet,
        sheet_name: "Timing".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    }
}

/// The page and the run of elements in the Timing diagrams layer.
fn page(sheet: &SheetSnapshot, opts: &PdfOptions) -> (SvgRenderContext, std::ops::Range<usize>) {
    let (w, h) = opts.page_size.dimensions_mm(opts.orientation);
    let (svg, spans) = SvgRenderContext::from_sheet_layered(sheet, opts, w, h, 72.0 / 25.4, None);
    let run = (0..svg.elements.len())
        .find_map(|i| match spans.starting_at(i) {
            Some((PdfLayer::TimingDiagrams, end)) => Some(i..end),
            _ => None,
        })
        .unwrap_or(0..0);
    (svg, run)
}

fn bytes((r, g, b): (f32, f32, f32)) -> [u8; 4] {
    opaque((r, g, b))
}

/// The opaque colours the run's elements stroke and fill in.
fn colours(svg: &SvgRenderContext, run: &std::ops::Range<usize>) -> Vec<[u8; 4]> {
    svg.elements[run.clone()]
        .iter()
        .flat_map(|element| match element {
            SvgElement::Path { style, .. } => [style.stroke_rgb, style.fill_rgb],
            _ => [None, None],
        })
        .flatten()
        .map(bytes)
        .collect()
}

#[test]
fn a_diagram_draws_as_paths_above_the_wires_in_its_layer() {
    let opts = PdfOptions::default();
    let (svg, run) = page(&snapshot(GOOD), &opts);
    assert!(run.len() > 5, "the frame and the diagram: {run:?}");
    assert_eq!(run.end, svg.elements.len(), "nothing is drawn over it");
    let wire = bytes(opts.palette.wire);
    let wire_at = svg.elements.iter().position(|e| {
        matches!(e, SvgElement::Path { style, .. } if style.stroke_rgb.map(bytes) == Some(wire)
            && style.stroke_width > 0.0)
    });
    assert!(
        wire_at.is_some_and(|at| at < run.start),
        "the wire is under it"
    );
    assert!(
        svg.elements[run.clone()]
            .iter()
            .all(|e| matches!(e, SvgElement::Path { .. })),
        "the text is outlines, not text"
    );
    assert!(
        colours(&svg, &run).contains(&wire),
        "waves in the wire colour"
    );
    assert!(svg.broken_timing.is_empty());
    assert!(svg.svg_document().contains("<path"));
}

#[test]
fn the_include_switch_leaves_every_diagram_out() {
    let opts = PdfOptions {
        include_timing_diagrams: false,
        ..PdfOptions::default()
    };
    let (svg, run) = page(&snapshot(GOOD), &opts);
    assert!(run.is_empty(), "nothing in the layer");
    let (with, _) = page(&snapshot(GOOD), &PdfOptions::default());
    assert!(svg.elements.len() < with.elements.len());
    let (broken, _) = page(&snapshot(BROKEN), &opts);
    assert!(
        broken.broken_timing.is_empty(),
        "a hidden diagram is not listed"
    );
}

/// Caner, 2026-12-05: a broken diagram prints its last good drawing,
/// greyed (`ink4` for every ink), and is listed with its name and error.
#[test]
fn a_broken_diagram_prints_its_last_good_drawing_greyed() {
    let mut opts = PdfOptions::default();
    opts.timing_last_good
        .insert(Path::new(SHEET), DIAGRAM, Arc::from(GOOD));
    let (svg, run) = page(&snapshot(BROKEN), &opts);
    assert!(run.len() > 5, "the greyed drawing: {run:?}");
    let print = TimingPalette::print(&opts.palette);
    let drawn = colours(&svg, &run);
    assert!(!drawn.contains(&print.wave), "no wave ink left: {drawn:?}");
    assert!(drawn.contains(&mix(print.paper, print.ink, 0.45)), "ink4");
    let [broken] = svg.broken_timing.as_slice() else {
        panic!("one listed: {:?}", svg.broken_timing);
    };
    assert_eq!(broken.sheet, "Timing");
    assert_eq!(broken.name, "Timing diagram 1");
    assert!(
        broken.error.starts_with("line 1, column "),
        "{}",
        broken.error
    );
}

/// #3522 review: a copied sheet holds the same diagram id, so the last good
/// drawing is kept per sheet file; a broken diagram prints its own sheet's,
/// named by that drawing's head text.
#[test]
fn a_broken_diagram_prints_the_last_good_drawing_of_its_own_sheet() {
    let head = |text: &str| {
        format!(
            r#"{{ "signal": [ {{ "name": "clk", "wave": "p..." }} ], "head": {{ "text": "{text}" }} }}"#
        )
    };
    let mut opts = PdfOptions::default();
    opts.timing_last_good.insert(
        Path::new("copy.snxsch"),
        DIAGRAM,
        Arc::from(head("from the copy")),
    );
    opts.timing_last_good
        .insert(Path::new(SHEET), DIAGRAM, Arc::from(head("its own")));
    let (svg, _) = page(&snapshot(BROKEN), &opts);
    let names: Vec<&str> = svg.broken_timing.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["its own"]);
}

#[test]
fn a_diagram_that_never_drew_prints_its_empty_frame() {
    let (svg, run) = page(&snapshot(BROKEN), &PdfOptions::default());
    assert_eq!(run.len(), 1, "the frame alone");
    assert_eq!(svg.broken_timing.len(), 1);
}

#[test]
fn the_pdf_lists_a_broken_diagram_for_the_export_summary() {
    let mut ctx = crate::pdf::tests::sample_ctx(1);
    ctx.sheets[0] = snapshot(BROKEN);
    let mut opts = PdfOptions::default();
    opts.timing_last_good
        .insert(Path::new(SHEET), DIAGRAM, Arc::from(GOOD));
    let out = PdfExporter
        .export(&ctx, &opts)
        .expect("a broken diagram is no refusal");
    assert!(out.bytes.starts_with(b"%PDF-"));
    let names: Vec<&str> = (out.broken_timing_diagrams.iter())
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names, ["Timing diagram 1"]);
    ctx.sheets[0] = snapshot(GOOD);
    let out = PdfExporter.export(&ctx, &opts).expect("export");
    assert!(out.broken_timing_diagrams.is_empty());
}
