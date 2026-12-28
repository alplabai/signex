//! #4373: the picture of a placed part is in the SVG document, the preview
//! and the PDF, in the frame the canvas draws it in, turned and flipped with
//! the part.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use signex_types::image_asset::content_hash;
use signex_types::project::{StoredNotFittedStyle, VariantSettings};
use signex_types::schematic::{
    Graphic, LibGraphic, LibSymbol, NOT_FITTED_PAPER_SHARE, NotFittedStyle, Point, SchImage,
    SchematicSheet, Symbol,
};

use super::images::PictureAxes;
use super::*;
use crate::pdf::PdfOptions;
use crate::pdf::layout::PageTransform;
use crate::pdf::optional_content::{LayerSpans, PdfLayer};
use crate::{ExportContext, Exporter, PdfExporter, ProjectMetadata, SheetSnapshot};

const FILE: &str = "assets/images/logo.png";

/// A 2 x 1 px picture: red on the left, blue on the right.
fn png() -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
    pixmap.pixels_mut()[0] = tiny_skia::PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
    pixmap.pixels_mut()[1] = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 255, 255).unwrap();
    pixmap.encode_png().unwrap()
}

/// A sheet with one part at (100, 50) whose body holds a 4 x 2 mm picture
/// from (1, 1) to (5, 3) in library space.
fn snapshot(rotation: f64, mirror_x: bool, mirror_y: bool) -> SheetSnapshot {
    let picture = SchImage::new(
        uuid::Uuid::from_u128(7),
        Point::new(1.0, 1.0),
        (4.0, 2.0),
        FILE.into(),
        content_hash(&png()),
    );
    let mut lib: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Image(picture),
        authored_fill: None,
    });
    let mut sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    sheet.lib_symbols.insert("lib:logo".into(), lib);
    sheet.symbols.push(Symbol {
        lib_id: "lib:logo".into(),
        position: Point::new(100.0, 50.0),
        rotation,
        mirror_x,
        mirror_y,
        unit: 1,
        ..Default::default()
    });
    SheetSnapshot {
        path: PathBuf::from("test.snxsch"),
        schematic: sheet,
        sheet_name: "Sheet1".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    }
}

fn options() -> PdfOptions {
    let mut opts = PdfOptions::default();
    opts.images
        .insert(FILE, content_hash(&png()), Arc::from(png().as_slice()));
    opts
}

fn page_of(snapshot: &SheetSnapshot, opts: &PdfOptions) -> SvgRenderContext {
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    SvgRenderContext::from_sheet(snapshot, opts, w_mm, h_mm, 72.0 / 25.4, None)
}

fn xform_of(snapshot: &SheetSnapshot, opts: &PdfOptions) -> PageTransform {
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    PageTransform::new(snapshot, w_mm, h_mm, opts, 72.0 / 25.4)
}

/// The box and turn of the one image element on the page.
fn the_image(ctx: &SvgRenderContext) -> ((f32, f32, f32, f32), Option<ImageTurn>) {
    let found: Vec<_> = ctx
        .elements
        .iter()
        .filter_map(|e| match e {
            SvgElement::Image {
                x,
                y,
                width,
                height,
                turn,
                ..
            } => Some(((*x, *y, *width, *height), *turn)),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "one picture on the page");
    found[0]
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 1e-2 && (a.1 - b.1).abs() < 1e-2
}

#[test]
fn an_unturned_part_exports_its_picture_in_the_box_without_a_turn() {
    let snapshot = snapshot(0.0, false, false);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    let ((x, y, w, h), turn) = the_image(&ctx);

    assert_eq!(turn, None);
    // The box (101, 47) to (105, 49) of the canvas frame.
    assert!(near((x, y), (xform.x(101.0), xform.px_y(47.0))), "{x} {y}");
    assert!(near((w, h), (xform.x(105.0) - x, xform.px_y(49.0) - y)));
    let svg = ctx.svg_document();
    assert!(svg.contains("<image x="), "{svg}");
    assert!(svg.contains("href=\"data:image/png;base64,"));
}

#[test]
fn a_turned_part_exports_its_picture_turned() {
    let snapshot = snapshot(90.0, false, false);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    let (rect, turn) = the_image(&ctx);

    let turn = turn.expect("a turn");
    assert!((turn.rotation_deg + 90.0).abs() < 1e-3, "{turn:?}");
    assert!(!turn.flipped);
    // The canvas frame: top-left (97, 49), top edge up the page.
    let axes = PictureAxes::of(rect, Some(turn));
    assert!(
        near(axes.origin, (xform.x(97.0), xform.px_y(49.0))),
        "{axes:?}"
    );
    let across = (axes.across.0, axes.across.1);
    assert!(near(across, (0.0, xform.px_y(45.0) - xform.px_y(49.0))));
    assert!(near(axes.down, (xform.x(99.0) - xform.x(97.0), 0.0)));
    let svg = ctx.svg_document();
    assert!(svg.contains("transform=\"matrix("), "{svg}");
}

#[test]
fn a_mirrored_part_exports_its_picture_flipped() {
    let snapshot = snapshot(0.0, false, true);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    let (rect, turn) = the_image(&ctx);

    let turn = turn.expect("a turn");
    assert!(turn.flipped);
    assert!(turn.rotation_deg.abs() < 1e-3, "{turn:?}");
    // The picture's left edge is the box's right edge (99, 47), and it
    // reads right to left across the box.
    let axes = PictureAxes::of(rect, Some(turn));
    assert!(near(axes.origin, (xform.x(99.0), xform.px_y(47.0))));
    assert!(near(axes.across, (xform.x(95.0) - xform.x(99.0), 0.0)));
    assert!(near(axes.down, (0.0, xform.px_y(49.0) - xform.px_y(47.0))));
}

/// The pixel at the world point `(x, y)` of the preview of `ctx`.
fn pixel(ctx: &SvgRenderContext, xform: &PageTransform, (x, y): (f64, f64)) -> [u8; 4] {
    let (w, h) = (ctx.width.ceil() as u32, ctx.height.ceil() as u32);
    let rgba = ctx.rasterize_rgba(w, h).expect("a raster");
    let (px, py) = (xform.x(x) as usize, xform.px_y(y) as usize);
    let at = (py * w as usize + px) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] > 200 && p[1] < 60 && p[2] < 60
}

fn is_blue(p: [u8; 4]) -> bool {
    p[2] > 200 && p[0] < 60 && p[1] < 60
}

#[test]
fn the_preview_paints_an_upright_picture_red_left_blue_right() {
    let snapshot = snapshot(0.0, false, false);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    assert!(is_red(pixel(&ctx, &xform, (102.0, 48.0))));
    assert!(is_blue(pixel(&ctx, &xform, (104.0, 48.0))));
}

#[test]
fn the_preview_paints_a_mirrored_picture_blue_left_red_right() {
    let snapshot = snapshot(0.0, false, true);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    // The frame is (95, 47) to (99, 49).
    assert!(is_blue(pixel(&ctx, &xform, (96.0, 48.0))));
    assert!(is_red(pixel(&ctx, &xform, (98.0, 48.0))));
}

#[test]
fn the_preview_paints_a_turned_picture_with_its_left_edge_down() {
    let snapshot = snapshot(90.0, false, false);
    let opts = options();
    let ctx = page_of(&snapshot, &opts);
    let xform = xform_of(&snapshot, &opts);

    // The frame is (97, 45) to (99, 49): the picture's left (red) end is
    // at the bottom of the page.
    assert!(is_red(pixel(&ctx, &xform, (98.0, 48.0))));
    assert!(is_blue(pixel(&ctx, &xform, (98.0, 46.0))));
}

#[test]
fn a_part_picture_with_no_bytes_leaves_no_image() {
    let snapshot = snapshot(0.0, false, false);
    let ctx = page_of(&snapshot, &PdfOptions::default());

    assert!(
        !ctx.elements
            .iter()
            .any(|e| matches!(e, SvgElement::Image { .. }))
    );
}

#[test]
fn a_pdf_embeds_the_picture_of_a_turned_part_once() {
    let ctx = ExportContext {
        sheets: vec![snapshot(90.0, false, true), snapshot(0.0, false, false)],
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };

    let out = PdfExporter.export(&ctx, &options()).expect("export");

    let text = String::from_utf8_lossy(&out.bytes);
    assert!(text.contains("/Subtype /Image"), "an image object");
    assert!(text.contains("/Im0 Do"), "painted on the page");
    assert_eq!(text.matches("/Subtype /Image").count(), 1, "one object");
    assert!(out.blank_images.is_empty(), "{:?}", out.blank_images);
}

/// The page of the part, not fitted (DNP) when `dnp`, printed with the
/// not-fitted look on in the project's style `style`, and its layer runs.
fn printed(dnp: bool, style: NotFittedStyle) -> (SvgRenderContext, LayerSpans) {
    rev4381_printed_of(snapshot(0.0, false, false), dnp, style)
}

/// [`printed`] of the given sheet.
fn rev4381_printed_of(
    mut snapshot: SheetSnapshot,
    dnp: bool,
    style: NotFittedStyle,
) -> (SvgRenderContext, LayerSpans) {
    snapshot.schematic.symbols[0].dnp = dnp;
    let settings = VariantSettings {
        not_fitted_style: Some(StoredNotFittedStyle::Known(style)),
        ..VariantSettings::default()
    };
    let opts = PdfOptions {
        draw_not_fitted: true,
        ..options()
    };
    let (refdes, nets) = (HashMap::new(), HashMap::new());
    let inputs = SvgEvaluatorInputs {
        special_strings: None,
        global_refdes: &refdes,
        net_name_by_symbol_pin: &nets,
        cell: "",
        variant_settings: Some(&settings),
        placed_fits: None,
        drawn_values: None,
    };
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    SvgRenderContext::from_sheet_layered(&snapshot, &opts, w_mm, h_mm, 72.0 / 25.4, Some(&inputs))
}

/// Each picture on the page: its element index and opacity.
fn pictures(ctx: &SvgRenderContext) -> Vec<(usize, f32)> {
    (ctx.elements.iter().enumerate())
        .filter_map(|(i, e)| match e {
            SvgElement::Image { opacity, .. } => Some((i, *opacity)),
            _ => None,
        })
        .collect()
}

/// The indexes of the strokes in the not-fitted cross's ink.
fn rev4381_cross(ctx: &SvgRenderContext) -> Vec<usize> {
    let error = options().palette.error;
    (ctx.elements.iter().enumerate())
        .filter_map(|(i, e)| match e {
            SvgElement::Path { style, .. } if style.stroke_rgb == Some(error) => Some(i),
            _ => None,
        })
        .collect()
}

/// The marks each style that draws the body as fitted leaves on the page:
/// the cross strokes and the badge texts.
fn rev4381_marks(border: bool, dnp: bool, style: NotFittedStyle) -> (usize, Vec<String>) {
    let mut snapshot = snapshot(0.0, false, false);
    let body = snapshot.schematic.lib_symbols.get_mut("lib:logo").unwrap();
    let Graphic::Image(picture) = &mut body.graphics[0].graphic else {
        panic!("the body is the picture");
    };
    picture.border = border;
    let (ctx, _) = rev4381_printed_of(snapshot, dnp, style);
    assert_eq!(pictures(&ctx).len(), 1, "control: the picture is printed");
    let badges = (ctx.elements.iter())
        .filter_map(|e| match e {
            SvgElement::Text { text, .. } if text == "NF" || text == "Δ" => Some(text.clone()),
            _ => None,
        })
        .collect();
    (rev4381_cross(&ctx).len(), badges)
}

#[test]
fn rev4381_a_not_fitted_part_drawn_as_a_borderless_picture_still_carries_its_mark() {
    let mut unmarked = Vec::new();
    for style in [
        NotFittedStyle::Cross,
        NotFittedStyle::Marked,
        NotFittedStyle::Delta,
    ] {
        let fitted = rev4381_marks(true, false, style);
        assert_eq!(fitted, (0, Vec::new()), "control: a fitted part, {style:?}");
        let bordered = rev4381_marks(true, true, style);
        assert_ne!(bordered, fitted, "control: a bordered picture, {style:?}");
        if rev4381_marks(false, true, style) == fitted {
            unmarked.push(style);
        }
    }
    assert!(unmarked.is_empty(), "no not-fitted mark in {unmarked:?}");
}

#[test]
fn rev4381_the_cross_of_a_not_fitted_part_is_painted_over_its_picture() {
    let mut covered = Vec::new();
    for style in [NotFittedStyle::Cross, NotFittedStyle::GreyCross] {
        let mut snapshot = snapshot(0.0, false, false);
        // A body outline of the picture's own box, so the cross has a box.
        let body = snapshot.schematic.lib_symbols.get_mut("lib:logo").unwrap();
        body.graphics.insert(
            0,
            LibGraphic {
                unit: 0,
                body_style: 1,
                graphic: Graphic::Rectangle {
                    start: Point::new(1.0, 1.0),
                    end: Point::new(5.0, 3.0),
                    width: 0.25,
                    fill: signex_types::schematic::FillType::None,
                },
                authored_fill: None,
            },
        );
        let (ctx, _) = rev4381_printed_of(snapshot, true, style);
        let cross = rev4381_cross(&ctx);
        assert_eq!(cross.len(), 2, "control: two strokes, {style:?}");
        let [(picture, opacity)] = pictures(&ctx)[..] else {
            panic!("control: one picture, {style:?}");
        };
        if cross.iter().any(|&stroke| stroke < picture) {
            covered.push((style, cross, picture, opacity));
        }
    }
    assert!(
        covered.is_empty(),
        "(style, strokes, picture painted after them, its opacity): {covered:?}"
    );
}

/// The layer of the run that holds element `index`.
fn layer_at(spans: &LayerSpans, index: usize) -> Option<PdfLayer> {
    (0..=index)
        .rev()
        .find_map(|i| spans.starting_at(i))
        .filter(|(_, end)| index < *end)
        .map(|(layer, _)| layer)
}

#[test]
fn a_not_fitted_part_whose_body_is_left_out_exports_no_picture() {
    for style in [NotFittedStyle::Hidden, NotFittedStyle::Outline] {
        let (ctx, _) = printed(true, style);

        assert!(pictures(&ctx).is_empty(), "{style:?}");
    }
}

#[test]
fn a_not_fitted_part_whose_body_is_greyed_exports_its_picture_greyed() {
    for style in [NotFittedStyle::Greyed, NotFittedStyle::GreyCross] {
        let (ctx, spans) = printed(true, style);

        let found = pictures(&ctx);
        assert_eq!(found.len(), 1, "{style:?}");
        let (index, opacity) = found[0];
        assert!(
            (opacity - (1.0 - NOT_FITTED_PAPER_SHARE)).abs() < 1e-6,
            "{style:?}: {opacity}"
        );
        assert_eq!(layer_at(&spans, index), Some(PdfLayer::NotFittedParts));
    }
}

#[test]
fn a_not_fitted_part_whose_body_draws_as_fitted_exports_its_picture_as_is() {
    for style in [
        NotFittedStyle::Cross,
        NotFittedStyle::Marked,
        NotFittedStyle::Delta,
    ] {
        let (ctx, spans) = printed(true, style);

        let found = pictures(&ctx);
        assert_eq!(found.len(), 1, "{style:?}");
        assert_eq!(found[0].1, 1.0, "{style:?}");
        assert_eq!(layer_at(&spans, found[0].0), Some(PdfLayer::NotFittedParts));
    }
}

#[test]
fn a_fitted_part_exports_its_picture_in_the_parts_layer() {
    let (ctx, spans) = printed(false, NotFittedStyle::Hidden);

    let found = pictures(&ctx);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, 1.0);
    assert_eq!(layer_at(&spans, found[0].0), Some(PdfLayer::Parts));
}
