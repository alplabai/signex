//! Page layout helpers: bounding box, fit-to-page scale, coordinate mapping.
//!
//! Both the PDF exporter and the preview rasteriser use the same logic so
//! that preview thumbnails match the exported PDF exactly.

use super::{Margins, PdfOptions, PdfScale};
use crate::SheetSnapshot;
use signex_types::schematic::{SchDrawing, arc_polyline, lower_placed_symbol, primitives_bounds};

/// Bounding box of all schematic content (wires, buses, symbols, labels,
/// junctions, notes, child sheets) in mm.
///
/// Returns `(x_min, y_min, x_max, y_max)`. Falls back to `(0, 0, 100, 100)`
/// when the sheet is empty. A timing diagram is drawn with the text em
/// `text_mm`.
pub fn schematic_bbox(sheet: &SheetSnapshot, text_mm: f64) -> (f64, f64, f64, f64) {
    let mut x_min = f64::INFINITY;
    let mut y_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;

    let mut extend = |x: f64, y: f64| {
        x_min = x_min.min(x);
        x_max = x_max.max(x);
        y_min = y_min.min(y);
        y_max = y_max.max(y);
    };

    for wire in &sheet.schematic.wires {
        extend(wire.start.x, wire.start.y);
        extend(wire.end.x, wire.end.y);
    }

    for sym in &sheet.schematic.symbols {
        let lowered = lower_placed_symbol(
            sheet.schematic.body_of(sym),
            sym,
            &signex_types::schematic::SchematicDefaults::BUILT_IN,
        );
        match primitives_bounds(&lowered) {
            // The drawn body, pins and graphics, in world space.
            Some(b) => {
                extend(b.min_x, b.min_y);
                extend(b.max_x, b.max_y);
            }
            // No library body to measure: approximate it.
            None => {
                extend(sym.position.x - 5.0, sym.position.y - 5.0);
                extend(sym.position.x + 5.0, sym.position.y + 5.0);
            }
        }
    }

    for label in &sheet.schematic.labels {
        extend(label.position.x, label.position.y);
    }

    let sch = &sheet.schematic;
    for bus in &sch.buses {
        extend(bus.start.x, bus.start.y);
        extend(bus.end.x, bus.end.y);
    }
    for entry in &sch.bus_entries {
        extend(entry.position.x, entry.position.y);
        extend(
            entry.position.x + entry.size.0,
            entry.position.y + entry.size.1,
        );
    }
    for j in &sch.junctions {
        extend(j.position.x, j.position.y);
    }
    for nc in &sch.no_connects {
        extend(nc.position.x, nc.position.y);
    }
    for note in &sch.text_notes {
        extend(note.position.x, note.position.y);
    }
    for cs in &sch.child_sheets {
        extend(cs.position.x, cs.position.y);
        extend(cs.position.x + cs.size.0, cs.position.y + cs.size.1);
        // The stack behind a repeated sheet symbol (#1279) is part of it.
        if let Some(stack) = signex_types::schematic::RepeatStack::of(cs) {
            let [_, _, x1, y1] = stack.layers[0].rect;
            extend(x1, y1);
        }
    }
    // Signal harness connectors and wires (#1280).
    if let Some(b) = sch.harness.extent() {
        extend(b.min_x, b.min_y);
        extend(b.max_x, b.max_y);
    }

    for drawing in &sch.drawings {
        match drawing {
            SchDrawing::Line {
                start, end, width, ..
            }
            | SchDrawing::Rect {
                start, end, width, ..
            } => {
                let h = width * 0.5;
                extend(start.x.min(end.x) - h, start.y.min(end.y) - h);
                extend(start.x.max(end.x) + h, start.y.max(end.y) + h);
            }
            SchDrawing::Circle {
                center,
                radius,
                width,
                ..
            } => {
                let r = radius + width * 0.5;
                extend(center.x - r, center.y - r);
                extend(center.x + r, center.y + r);
            }
            SchDrawing::Arc {
                start,
                mid,
                end,
                width,
                ..
            } => {
                let h = width * 0.5;
                for p in arc_polyline(*start, *mid, *end) {
                    extend(p.x - h, p.y - h);
                    extend(p.x + h, p.y + h);
                }
            }
            SchDrawing::Polyline { points, width, .. } => {
                let h = width * 0.5;
                for p in points {
                    extend(p.x - h, p.y - h);
                    extend(p.x + h, p.y + h);
                }
            }
            SchDrawing::Bezier(_)
            | SchDrawing::Dimension(_)
            | SchDrawing::Table(_)
            | SchDrawing::Image(_)
            | SchDrawing::Curve(_) => {
                for p in crate::svg::annotation_extent(drawing) {
                    extend(p.x, p.y);
                }
            }
            // Laid out at the export's text size, not the stored size (#3623).
            SchDrawing::TimingDiagram(t) => {
                let [w, h] = crate::timing::timing_frame_mm(t, text_mm);
                let (lo, hi) = crate::timing::TimingPlacement::of(t, (w, h)).bounds();
                extend(lo[0], lo[1]);
                extend(hi[0], hi[1]);
            }
        }
    }

    if x_min.is_infinite() || x_max.is_infinite() {
        (0.0, 0.0, 100.0, 100.0)
    } else {
        (x_min, y_min, x_max, y_max)
    }
}

/// Whether the sheet has none of the content [`schematic_bbox`] measures;
/// its box is then a placeholder, not geometry.
fn sheet_is_empty(sheet: &SheetSnapshot) -> bool {
    let s = &sheet.schematic;
    s.wires.is_empty()
        && s.symbols.is_empty()
        && s.labels.is_empty()
        && s.buses.is_empty()
        && s.bus_entries.is_empty()
        && s.junctions.is_empty()
        && s.no_connects.is_empty()
        && s.text_notes.is_empty()
        && s.child_sheets.is_empty()
        && s.drawings.is_empty()
}

/// The sheet's paper `(width_mm, height_mm)`, read through the shared
/// sheet-size model so the printed page matches the canvas frame.
pub fn sheet_paper_mm(sheet: &SheetSnapshot) -> (f64, f64) {
    sheet.schematic.paper_mm()
}

/// Scale factor that fits the content bounding box into the printable area
/// (page minus margins).
///
/// - Never upscales beyond `1.0`.
/// - Treats content width/height < 1 mm as 1 mm to avoid division by zero.
pub fn fit_to_page_scale(
    page_w_mm: f64,
    page_h_mm: f64,
    margins: &Margins,
    bbox: (f64, f64, f64, f64),
) -> f64 {
    let (x1, y1, x2, y2) = bbox;
    let printable_w = (page_w_mm - margins.left_mm - margins.right_mm).max(1.0);
    let printable_h = (page_h_mm - margins.top_mm - margins.bottom_mm).max(1.0);
    let content_w = (x2 - x1).max(1.0);
    let content_h = (y2 - y1).max(1.0);
    (printable_w / content_w)
        .min(printable_h / content_h)
        .min(1.0)
}

/// Resolved coordinate transform for a single page.
///
/// Converts schematic coordinates (mm, top-left origin, Y down) to the
/// layout coordinate space (any unit, origin and axis direction
/// determined by the caller).
#[derive(Debug, Clone, Copy)]
pub struct PageTransform {
    /// Multiplier: schematic mm → output units (pt or px).
    pub mm_to_unit: f64,
    /// X translation in output units applied after scaling.
    pub translate_x: f64,
    /// Y translation in output units applied after scaling.
    pub translate_y: f64,
}

impl PageTransform {
    /// Build a transform for the given sheet, page dimensions and options.
    ///
    /// With the sheet frame on (`include_title_block`), the sheet's whole
    /// paper rectangle is laid out on the page, so content keeps its place
    /// relative to the frame and title block exactly as on the canvas
    /// (#1134). Content past the paper (parts dropped off-sheet, or a size
    /// set in Page Options but not saved) widens the box rather than being
    /// cut off. Without the frame, the content's bounding box is laid out.
    ///
    /// `mm_per_unit` is the number of mm in one output unit:
    /// - PDF: `25.4 / 72.0` (one point = 1/72 inch = 25.4/72 mm)
    /// - Pixels: `25.4 / dpi`
    pub fn new(
        sheet: &SheetSnapshot,
        page_w_mm: f64,
        page_h_mm: f64,
        opts: &PdfOptions,
        units_per_mm: f64,
    ) -> Self {
        let content = schematic_bbox(sheet, opts.schematic_defaults.placed_text_mm());
        let bbox = if opts.include_title_block {
            let (w, h) = sheet_paper_mm(sheet);
            if sheet_is_empty(sheet) {
                (0.0, 0.0, w, h)
            } else {
                (
                    content.0.min(0.0),
                    content.1.min(0.0),
                    content.2.max(w),
                    content.3.max(h),
                )
            }
        } else {
            content
        };
        Self::for_box(
            bbox,
            page_w_mm,
            page_h_mm,
            &opts.margins,
            &opts.scale,
            units_per_mm,
        )
    }

    /// Place the sheet-space box `bbox` at the top-left margin corner,
    /// scaled per `scale_mode`.
    pub fn for_box(
        bbox: (f64, f64, f64, f64),
        page_w_mm: f64,
        page_h_mm: f64,
        margins: &Margins,
        scale_mode: &PdfScale,
        units_per_mm: f64,
    ) -> Self {
        let (bbox_x1, bbox_y1, _, _) = bbox;

        let content_scale = match scale_mode {
            PdfScale::FitToPage => fit_to_page_scale(page_w_mm, page_h_mm, margins, bbox),
            PdfScale::OneToOne => 1.0,
            PdfScale::Percent(p) => p / 100.0,
        };

        let mm_to_unit = units_per_mm * content_scale;

        // Place the top-left of the content bbox at the top-left margin corner.
        let translate_x = margins.left_mm * units_per_mm - bbox_x1 * mm_to_unit;
        let translate_y = margins.top_mm * units_per_mm - bbox_y1 * mm_to_unit;

        Self {
            mm_to_unit,
            translate_x,
            translate_y,
        }
    }

    /// Map a schematic X coordinate to output units.
    #[inline]
    pub fn x(&self, sch_x: f64) -> f32 {
        (sch_x * self.mm_to_unit + self.translate_x) as f32
    }

    /// Map a schematic Y coordinate to a **PDF Y** coordinate.
    ///
    /// PDF origin is bottom-left, Y increases upward, so we flip.
    #[inline]
    pub fn pdf_y(&self, sch_y: f64, page_h_units: f32) -> f32 {
        page_h_units - (sch_y * self.mm_to_unit + self.translate_y) as f32
    }

    /// Map a schematic Y coordinate to a **pixel Y** coordinate.
    ///
    /// Pixels origin is top-left, Y increases downward — same as schematic,
    /// no flip needed.
    #[inline]
    pub fn px_y(&self, sch_y: f64) -> f32 {
        (sch_y * self.mm_to_unit + self.translate_y) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{Point, Wire};

    fn sheet_with_wire(paper: &str) -> SheetSnapshot {
        let mut schematic = signex_types::schematic::SchematicSheet {
            paper_size: paper.into(),
            ..Default::default()
        };
        schematic.wires.push(Wire {
            start: Point::new(100.0, 50.0),
            end: Point::new(150.0, 80.0),
            stroke_width: 0.15,
            ..Default::default()
        });
        SheetSnapshot {
            path: "/p/a.snxsch".into(),
            schematic,
            sheet_name: "A".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }
    }

    #[test]
    fn bbox_covers_buses() {
        let mut sheet = sheet_with_wire("A4");
        sheet.schematic.buses.push(signex_types::schematic::Bus {
            uuid: uuid::Uuid::nil(),
            start: Point::new(10.0, 5.0),
            end: Point::new(230.0, 120.0),
            ..Default::default()
        });
        assert_eq!(schematic_bbox(&sheet, 1.27), (10.0, 5.0, 230.0, 120.0));
    }

    #[test]
    fn drawings_and_symbol_bodies_past_the_wires_are_inside_the_fit_box() {
        use signex_types::schematic::{
            FillType, Graphic, LibGraphic, LibSymbol, SchDrawing, Symbol,
        };
        let mut sheet = sheet_with_wire("A4");
        let lib: LibSymbol = serde_json::from_value(serde_json::json!({"id": "T:Big"})).unwrap();
        let mut lib = lib;
        lib.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Rectangle {
                start: Point::new(-2.0, -2.0),
                end: Point::new(2.0, 40.0),
                width: 0.2,
                fill: FillType::None,
            },
            authored_fill: None,
        });
        sheet.schematic.lib_symbols.insert("T:Big".into(), lib);
        sheet.schematic.symbols.push(Symbol {
            lib_id: "T:Big".into(),
            position: Point::new(450.0, 60.0),
            ..Default::default()
        });
        sheet.schematic.drawings.push(SchDrawing::Rect {
            uuid: uuid::Uuid::nil(),
            start: Point::new(10.0, 10.0),
            end: Point::new(400.0, 300.0),
            width: 0.2,
            fill: FillType::None,
            stroke_color: None,
            locked: false,
        });
        let (x1, y1, x2, y2) = schematic_bbox(&sheet, 1.27);
        assert!(x1 <= 10.0 && y1 <= 10.0 && x2 >= 452.0 && y2 >= 300.0);
        // The symbol body reaches 2 mm right of its origin, past the drawing.
        let opts = PdfOptions {
            include_title_block: false,
            ..PdfOptions::default()
        };
        let xform = PageTransform::new(&sheet, 297.0, 210.0, &opts, 1.0);
        for (x, y) in [(10.0, 10.0), (400.0, 300.0), (452.0, 60.0)] {
            let (px, py) = (xform.x(x) as f64, xform.px_y(y) as f64);
            assert!(
                (10.0 - 1e-6..=287.0 + 1e-6).contains(&px)
                    && (10.0 - 1e-6..=200.0 + 1e-6).contains(&py),
                "({x},{y}) lands off the page at ({px},{py})"
            );
        }
    }

    #[test]
    fn named_paper_sizes_read_like_the_canvas() {
        assert_eq!(sheet_paper_mm(&sheet_with_wire("A4")), (297.0, 210.0));
        assert_eq!(sheet_paper_mm(&sheet_with_wire("A3")), (420.0, 297.0));
        assert_eq!(sheet_paper_mm(&sheet_with_wire("Letter")), (279.4, 215.9));
        assert_eq!(sheet_paper_mm(&sheet_with_wire("")), (297.0, 210.0));
    }

    #[test]
    fn with_the_frame_on_the_sheet_paper_fills_the_printable_area() {
        let sheet = sheet_with_wire("A4");
        let opts = PdfOptions::default();
        assert!(opts.include_title_block);
        let xform = PageTransform::new(&sheet, 297.0, 210.0, &opts, 1.0);
        // The sheet's top-left corner sits at the margin corner, and the
        // sheet is scaled to fit inside the margins.
        assert!((xform.x(0.0) - 10.0).abs() < 1e-4);
        assert!((xform.px_y(0.0) - 10.0).abs() < 1e-4);
        let scale = ((297.0 - 20.0) / 297.0_f64).min((210.0 - 20.0) / 210.0);
        assert!((xform.mm_to_unit - scale).abs() < 1e-9);
    }

    #[test]
    fn content_past_the_paper_is_laid_out_not_cut_off() {
        // A wire at x = 500 on an A4 sheet: the box covers both the paper
        // and the wire, so the wire lands inside the printable area.
        let mut sheet = sheet_with_wire("A4");
        sheet.schematic.wires.push(Wire {
            start: Point::new(480.0, 50.0),
            end: Point::new(500.0, 50.0),
            stroke_width: 0.15,
            ..Default::default()
        });
        let opts = PdfOptions::default();
        let xform = PageTransform::new(&sheet, 297.0, 210.0, &opts, 1.0);
        let right = xform.x(500.0) as f64;
        assert!(
            right <= 297.0 - 10.0 + 1e-6,
            "wire end at {right} is off the page"
        );
        // The paper's corner still sits at the margin corner.
        assert!((xform.x(0.0) - 10.0).abs() < 1e-4);
        assert!((xform.px_y(0.0) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn with_the_frame_off_the_content_box_is_laid_out() {
        let sheet = sheet_with_wire("A4");
        let opts = PdfOptions {
            include_title_block: false,
            ..PdfOptions::default()
        };
        let xform = PageTransform::new(&sheet, 297.0, 210.0, &opts, 1.0);
        // The wire's top-left end lands on the margin corner at 1:1.
        assert!((xform.x(100.0) - 10.0).abs() < 1e-4);
        assert!((xform.px_y(50.0) - 10.0).abs() < 1e-4);
        assert!((xform.mm_to_unit - 1.0).abs() < 1e-9);
    }

    /// #3623: a timing diagram's frame is laid out from its source at the
    /// export's text size; the size the file stored is not read.
    #[test]
    fn a_timing_frame_is_laid_out_at_the_text_size_not_the_stored_size() {
        use signex_types::schematic::{SchDrawing, SchTimingDiagram, SchematicDefaults};
        const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
        let opts = PdfOptions {
            schematic_defaults: SchematicDefaults {
                text_size_pt: 20.0,
                ..SchematicDefaults::BUILT_IN
            },
            ..PdfOptions::default()
        };
        let text_mm = opts.schematic_defaults.placed_text_mm();
        let [w, h] = crate::timing::timing_size_mm(GOOD, text_mm).expect("it reads");
        assert!(w > 20.0, "wider than the page's slack: {w}");
        // At the stored size it ends on the paper's right edge; drawn, it
        // reaches past it.
        let at = Point::new(296.0, 100.0);
        let placed = |stored: [f64; 2]| {
            let mut sheet = sheet_with_wire("A4");
            let diagram =
                SchTimingDiagram::new(uuid::Uuid::from_u128(0x3623), at, GOOD.to_string(), stored);
            sheet
                .schematic
                .drawings
                .push(SchDrawing::TimingDiagram(diagram));
            PageTransform::new(&sheet, 297.0, 210.0, &opts, 1.0)
        };
        let stale = placed([1.0, 1.0]);
        let right = f64::from(stale.x(at.x + w));
        let bottom = f64::from(stale.px_y(at.y + h));
        assert!(
            right <= 287.0 + 1e-3,
            "the frame ends at {right}, off the page"
        );
        assert!(
            bottom <= 200.0 + 1e-3,
            "the frame ends at {bottom}, off the page"
        );
        let fresh = placed([w, h]);
        assert!((stale.mm_to_unit - fresh.mm_to_unit).abs() < 1e-12);
        assert!((stale.translate_x - fresh.translate_x).abs() < 1e-9);
    }
}
