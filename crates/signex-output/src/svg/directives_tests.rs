//! #2656: directives on the SVG page, and so on PDF pages and in print.

use signex_types::schematic::{
    BlanketPour, DirectiveDisplay, NetRules, directive_flag, directive_flag_line_origin,
};
use uuid::Uuid;

use super::*;
use crate::Exporter;
use crate::pdf::PdfExporter;

fn xform() -> PageTransform {
    PageTransform {
        mm_to_unit: 1.0,
        translate_x: 0.0,
        translate_y: 0.0,
    }
}

fn blanket(class: Option<&str>) -> SchDirective {
    SchDirective::Blanket {
        uuid: Uuid::from_u128(1),
        start: Point::new(20.0, 20.0),
        end: Point::new(60.0, 40.0),
        net_class: class.map(str::to_string),
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

fn mask() -> SchDirective {
    SchDirective::CompileMask {
        uuid: Uuid::from_u128(2),
        start: Point::new(20.0, 20.0),
        end: Point::new(60.0, 40.0),
    }
}

fn net_parameters() -> SchDirective {
    SchDirective::NetParameters {
        uuid: Uuid::from_u128(3),
        position: Point::new(100.0, 100.0),
        net_class: Some("POWER_IN".into()),
        diff_pair_class: None,
        rules: NetRules {
            width_mm: Some(0.8),
            clearance_mm: Some(0.3),
            ..Default::default()
        },
        show_on_flag: true,
        display: Default::default(),
        color: None,
        direction: Default::default(),
    }
}

fn sheet(directives: Vec<SchDirective>) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        directives,
        ..Default::default()
    }
}

fn drawn(s: &SchematicSheet, opts: &PdfOptions) -> Vec<SvgElement> {
    let mut out = Vec::new();
    push_directives(&mut out, s, &xform(), &SchematicPalette::classic(), opts);
    out
}

/// The (text, font) of every text element.
fn texts(out: &[SvgElement]) -> Vec<(&str, &str)> {
    out.iter()
        .filter_map(|e| match e {
            SvgElement::Text {
                text, font_alias, ..
            } => Some((text.as_str(), *font_alias)),
            _ => None,
        })
        .collect()
}

/// How many separate strokes the path elements hold.
fn strokes(out: &[SvgElement]) -> usize {
    out.iter()
        .map(|e| match e {
            SvgElement::Path { commands, .. } => commands
                .iter()
                .filter(|c| matches!(c, SvgPathCommand::MoveTo(_)))
                .count(),
            _ => 0,
        })
        .sum()
}

#[test]
fn a_classed_blanket_prints_its_outline_and_its_flag_in_the_directive_colour() {
    let out = drawn(
        &sheet(vec![blanket(Some("SW_NODE"))]),
        &PdfOptions::default(),
    );
    let palette = SchematicPalette::classic();
    assert_eq!(texts(&out), [("Net Class = SW_NODE", "F4")]);
    for e in &out {
        match e {
            SvgElement::Path { style, .. } => {
                assert_eq!(style.stroke_rgb, Some(palette.no_connect));
                assert_eq!(style.fill_rgb, None);
            }
            SvgElement::Text { fill_rgb, .. } => assert_eq!(*fill_rgb, palette.no_connect),
            SvgElement::Image { .. } => panic!("a directive draws no image"),
        }
    }
    // A dashed outline: more marks than its four edges, plus the flag box.
    assert!(strokes(&out) > 8, "{}", strokes(&out));
}

/// #4423: a blanket with its own look prints its outline solid in its
/// colour, and its fill at the back mixed into the paper; black and white
/// prints no fill.
#[test]
fn a_blanket_look_prints_its_colour_solid_line_and_mixed_fill() {
    use signex_types::net_class::NetLineStyle::Solid;
    let mut directive = blanket(None);
    directive.set_color(Some(signex_types::theme::Color::new(255, 0, 0, 255)));
    directive.set_region_fill(Some(signex_types::theme::Color::new(0, 0, 255, 255)));
    directive.set_region_line_style(Some(Solid));
    let s = sheet(vec![directive]);
    let out = drawn(&s, &PdfOptions::default());
    assert_eq!(strokes(&out), 4, "a solid outline is its four edges");
    let SvgElement::Path { style, .. } = &out[0] else {
        panic!("the outline is a path");
    };
    assert_eq!(style.stroke_rgb, Some((1.0, 0.0, 0.0)));

    let palette = SchematicPalette::classic();
    let mut fills = Vec::new();
    push_blanket_fills(&mut fills, &s, &xform(), &palette, &PdfOptions::default());
    assert_eq!(fills.len(), 1);
    let SvgElement::Path { style, .. } = &fills[0] else {
        panic!("the fill is a path");
    };
    let fill = style.fill_rgb.expect("filled");
    let alpha = 125.0 / 255.0;
    let want = palette.paper.2 * (1.0 - alpha) + alpha;
    assert!((fill.2 - want).abs() < 1e-4, "{fill:?}");
    assert_eq!(style.stroke_rgb, None);

    let mono = PdfOptions {
        colour_mode: crate::pdf::ColourMode::BlackAndWhite,
        ..PdfOptions::default()
    };
    let mut fills = Vec::new();
    push_blanket_fills(&mut fills, &s, &xform(), &palette, &mono);
    assert!(fills.is_empty());
}

/// How many pixels of a line, placed behind the circuit by default, show
/// on the page inside a blanket filled in `fill`. A line prints in the
/// palette's drawing ink, not its own colour, so the count looks for that.
fn line_pixels_in_a_blanket(fill: Option<signex_types::theme::Color>) -> usize {
    use signex_types::schematic::SchDrawing;

    let mut directive = blanket(None);
    directive.set_region_fill(fill);
    let mut ctx = crate::pdf::tests::sample_ctx(1);
    let snapshot = &mut ctx.sheets[0];
    snapshot.schematic = sheet(vec![directive]);
    snapshot.schematic.drawings.push(SchDrawing::Line {
        uuid: Uuid::from_u128(9),
        start: Point::new(30.0, 30.0),
        end: Point::new(50.0, 30.0),
        width: 0.5,
        stroke_color: None,
        locked: false,
    });
    let opts = PdfOptions::default();
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    let scale = 4.0;
    let page = crate::svg::SvgRenderContext::from_sheet(snapshot, &opts, w_mm, h_mm, scale, None);
    let xform = PageTransform::new(snapshot, w_mm, h_mm, &opts, scale);
    let (w, h) = (page.width.ceil() as usize, page.height.ceil() as usize);
    let rgba = page.rasterize_rgba(w as u32, h as u32).expect("a raster");
    let columns = xform.x(31.0) as usize..xform.x(49.0) as usize;
    let rows = xform.px_y(29.0) as usize..xform.px_y(31.0) as usize;
    let ink = opts.palette.symbol_stroke;
    let ink = [ink.0, ink.1, ink.2].map(|c| (c * 255.0).round() as i16);
    rows.flat_map(|y| columns.clone().map(move |x| (y * w + x) * 4))
        .filter(|&at| (0..3).all(|c| (i16::from(rgba[at + c]) - ink[c]).abs() <= 8))
        .count()
}

/// #4423 review: a blanket's fill goes under the drawings placed behind
/// the circuit, so a line inside a filled blanket still prints.
#[test]
fn a_drawing_behind_the_circuit_prints_over_a_filled_blanket() {
    let bare = line_pixels_in_a_blanket(None);
    assert!(bare > 0, "control: the line shows with no fill");
    let yellow = signex_types::theme::Color::new(255, 255, 0, 255);
    let filled = line_pixels_in_a_blanket(Some(yellow));
    assert!(filled > 0, "line pixels: no fill {bare}, filled {filled}");
}

/// #4358: a flag with its own colour prints in it, strokes and text alike.
#[test]
fn a_flag_with_its_own_colour_prints_in_it() {
    let mut directive = net_parameters();
    directive.set_color(Some(signex_types::theme::Color::new(0, 128, 255, 255)));
    let out = drawn(&sheet(vec![directive]), &PdfOptions::default());
    let ink = (0.0, 128.0 / 255.0, 1.0);
    assert!(!out.is_empty());
    for e in &out {
        match e {
            SvgElement::Path { style, .. } => assert_eq!(style.stroke_rgb, Some(ink)),
            SvgElement::Text { fill_rgb, .. } => assert_eq!(*fill_rgb, ink),
            SvgElement::Image { .. } => panic!("a directive draws no image"),
        }
    }
}

#[test]
fn a_net_parameters_flag_prints_its_lines_where_the_canvas_draws_them() {
    let directive = net_parameters();
    let out = drawn(&sheet(vec![directive.clone()]), &PdfOptions::default());
    assert_eq!(
        texts(&out),
        [
            ("Net Class = POWER_IN", "F4"),
            ("Width 0.8 mm · Clr 0.3 mm", "F3")
        ]
    );
    let flag = directive_flag(&directive).expect("a flag");
    let origin = directive_flag_line_origin(&flag, 1);
    let second = out
        .iter()
        .filter_map(|e| match e {
            SvgElement::Text { x, y, .. } => Some((*x, *y)),
            _ => None,
        })
        .nth(1)
        .expect("two lines");
    assert_eq!(
        second,
        (xform().x(origin.x), xform().px_y(origin.y)),
        "the canvas's line origin"
    );
    // The stem and the flag box, solid.
    assert_eq!(strokes(&out), 5);
}

#[test]
fn the_blankets_and_parameter_sets_options_hide_their_directives() {
    let s = sheet(vec![blanket(Some("SW_NODE")), net_parameters()]);
    let no_blankets = PdfOptions {
        include_blankets: false,
        ..PdfOptions::default()
    };
    assert_eq!(
        texts(&drawn(&s, &no_blankets)),
        [
            ("Net Class = POWER_IN", "F4"),
            ("Width 0.8 mm · Clr 0.3 mm", "F3")
        ]
    );
    let no_parameters = PdfOptions {
        include_parameter_sets: false,
        ..PdfOptions::default()
    };
    assert_eq!(
        texts(&drawn(&s, &no_parameters)),
        [("Net Class = SW_NODE", "F4")]
    );
}

fn diff_pair() -> SchDirective {
    SchDirective::DiffPair {
        uuid: Uuid::from_u128(4),
        position: Point::new(80.0, 80.0),
        class: Some("USB_90R".into()),
        display: Default::default(),
        color: None,
    }
}

fn masks_and_pairs_on() -> PdfOptions {
    PdfOptions {
        include_compile_masks: true,
        include_diff_pairs: true,
        ..PdfOptions::default()
    }
}

/// Compile Masks and Differential Pairs print only behind their own options,
/// off by default (decision of 2026-11-25): with the default options neither,
/// flag included, is printed.
#[test]
fn a_compile_mask_and_a_diff_pair_are_not_printed_by_default() {
    let defaults = PdfOptions::default();
    assert!(!defaults.include_compile_masks && !defaults.include_diff_pairs);
    assert!(drawn(&sheet(vec![mask(), diff_pair()]), &defaults).is_empty());
    let with_blanket = drawn(&sheet(vec![mask(), blanket(None), diff_pair()]), &defaults);
    let blanket_only = drawn(&sheet(vec![blanket(None)]), &defaults);
    assert_eq!(format!("{with_blanket:?}"), format!("{blanket_only:?}"));
}

#[test]
fn a_compile_mask_prints_dotted_with_no_flag_when_its_option_is_on() {
    let dotted = drawn(&sheet(vec![mask()]), &masks_and_pairs_on());
    let dashed = drawn(&sheet(vec![blanket(None)]), &masks_and_pairs_on());
    assert!(texts(&dotted).is_empty() && texts(&dashed).is_empty());
    assert!(
        strokes(&dotted) > strokes(&dashed),
        "dots are shorter marks"
    );
}

/// #3397: a pair in Box prints the canvas's coupled-pair glyph, with no
/// box and no text, its class included.
#[test]
fn a_diff_pair_prints_its_coupled_pair_glyph_when_its_option_is_on() {
    let pair = diff_pair();
    let out = drawn(&sheet(vec![pair.clone()]), &masks_and_pairs_on());
    assert!(texts(&out).is_empty(), "{out:?}");
    let glyph = directive_drawing(&pair, None, 1.0);
    assert_eq!(strokes(&out), glyph.strokes.len());
    assert!(glyph.plates.is_empty());
}

/// #3397: each Display style prints what the canvas draws: a Tag's pill
/// filled with the paper under its glyph and name, a Glyph only square.
#[test]
fn a_tag_prints_a_paper_filled_pill_and_glyph_only_a_square() {
    let palette = SchematicPalette::classic();
    let mut tag = net_parameters();
    tag.set_display(DirectiveDisplay::Tag);
    let out = drawn(&sheet(vec![tag]), &PdfOptions::default());
    assert_eq!(texts(&out), [("POWER_IN", "F3")]);
    let fills: Vec<_> = (out.iter())
        .filter_map(|e| match e {
            SvgElement::Path { style, .. } => style.fill_rgb,
            _ => None,
        })
        .collect();
    assert_eq!(fills, [palette.paper], "one pill, filled with the paper");

    let mut glyph = net_parameters();
    glyph.set_display(DirectiveDisplay::Glyph);
    let out = drawn(&sheet(vec![glyph]), &PdfOptions::default());
    assert!(texts(&out).is_empty());
    let filled = |e: &SvgElement| match e {
        SvgElement::Path { style, .. } => style.fill_rgb.is_some(),
        _ => false,
    };
    assert!(out.iter().any(filled), "the square");
}

/// A stem's junction dot (DECISIONS 2026-11-21) prints over a Glyph only
/// square on it: the page draws the directives before the dots.
#[test]
fn a_stem_dot_prints_over_the_plate_on_it() {
    let mut glyph = net_parameters();
    glyph.set_display(DirectiveDisplay::Glyph);
    let mut s = sheet(vec![glyph]);
    s.junctions.push(signex_types::schematic::Junction {
        position: Point::new(100.0, 100.0),
        ..Default::default()
    });
    let snapshot = crate::SheetSnapshot {
        path: std::path::PathBuf::from("test.snxsch"),
        schematic: s,
        sheet_name: "Sheet1".to_string(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = PdfOptions::default();
    let palette = opts.palette;
    let (w_mm, h_mm) = opts.page_size.dimensions_mm(opts.orientation);
    let page =
        crate::svg::SvgRenderContext::from_sheet(&snapshot, &opts, w_mm, h_mm, 72.0 / 25.4, None);
    let out = page.elements;
    let plate = (out.iter())
        .position(|e| {
            matches!(e, SvgElement::Path { style, .. }
                if style.fill_rgb == Some(palette.paper)
                    && style.stroke_rgb == Some(palette.no_connect))
        })
        .expect("the square");
    let dot = (out.iter())
        .position(|e| {
            matches!(e, SvgElement::Path { commands, style }
                if style.fill_rgb == Some(palette.junction)
                    && commands.iter().any(|c| matches!(c, SvgPathCommand::CubicTo(..))))
        })
        .expect("the dot");
    assert!(dot > plate, "the dot is drawn after the plate");
}

/// Each of the two options shows only its own kind.
#[test]
fn the_compile_masks_and_diff_pairs_options_are_apart() {
    let s = sheet(vec![mask(), diff_pair()]);
    let masks_only = PdfOptions {
        include_compile_masks: true,
        ..PdfOptions::default()
    };
    let pairs_only = PdfOptions {
        include_diff_pairs: true,
        ..PdfOptions::default()
    };
    assert_eq!(
        format!("{:?}", drawn(&s, &masks_only)),
        format!("{:?}", drawn(&sheet(vec![mask()]), &masks_and_pairs_on()))
    );
    assert_eq!(
        format!("{:?}", drawn(&s, &pairs_only)),
        format!(
            "{:?}",
            drawn(&sheet(vec![diff_pair()]), &masks_and_pairs_on())
        )
    );
}

/// A blanket without a class prints its dashed outline and no flag.
#[test]
fn a_classless_blanket_prints_a_dashed_outline_only() {
    let out = drawn(&sheet(vec![blanket(None)]), &PdfOptions::default());
    assert!(texts(&out).is_empty());
    assert!(strokes(&out) > 4, "dashes, not four edges");
}

/// With the default options the PDF page is the bare page byte for byte with
/// a mask and a pair on it; with their options on, it changes.
#[test]
fn a_pdf_page_is_unchanged_by_a_compile_mask_or_a_diff_pair() {
    let export = |directives: Vec<SchDirective>, opts: &PdfOptions| {
        let mut ctx = crate::pdf::tests::sample_ctx(1);
        ctx.sheets[0].schematic.directives = directives;
        PdfExporter.export(&ctx, opts).expect("export").bytes
    };
    let defaults = PdfOptions::default();
    assert!(export(vec![mask(), diff_pair()], &defaults) == export(Vec::new(), &defaults));
    let on = masks_and_pairs_on();
    assert!(export(vec![mask()], &on) != export(Vec::new(), &on));
    assert!(export(vec![diff_pair()], &on) != export(Vec::new(), &on));
}

#[test]
fn a_sheet_without_directives_prints_nothing_more() {
    assert!(drawn(&SchematicSheet::default(), &PdfOptions::default()).is_empty());
}

/// The PDF page draws them through the same elements: on, the page changes;
/// with its option off, it is the bare page byte for byte.
#[test]
fn a_pdf_page_draws_a_blanket_only_with_its_option_on() {
    let export = |directives: Vec<SchDirective>, include_blankets: bool| {
        let mut ctx = crate::pdf::tests::sample_ctx(1);
        ctx.sheets[0].schematic.directives = directives;
        let opts = PdfOptions {
            include_blankets,
            ..PdfOptions::default()
        };
        PdfExporter.export(&ctx, &opts).expect("export").bytes
    };
    let bare = export(Vec::new(), true);
    assert!(export(vec![blanket(Some("SW_NODE"))], true) != bare);
    assert!(export(vec![blanket(Some("SW_NODE"))], false) == bare);
}
