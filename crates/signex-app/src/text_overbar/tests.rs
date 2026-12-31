use iced::advanced::graphics::geometry::Glyph;
use signex_gfx::primitive::text::{TextHAlign, TextVAlign};

use super::*;
use crate::layout_probe::load_app_fonts;

const SIZE_PX: f32 = 40.0;

fn item(content: &str, overbars: Vec<std::ops::Range<usize>>) -> TextItem {
    TextItem {
        content: content.to_string(),
        position: [10.0, 20.0],
        size_mm: 1.27,
        color: [0.2, 0.4, 0.6, 1.0],
        h_align: TextHAlign::Left,
        v_align: TextVAlign::Center,
        overbars,
        ..Default::default()
    }
}

/// The pens (left end, baseline) of the glyphs the canvas draws for `text`.
fn pens(text: &TextItem) -> Vec<[f32; 2]> {
    let mut pens = Vec::new();
    canvas_text(text, text.content.clone(), SIZE_PX).visit_glyphs(|glyph| {
        if let Glyph::Outline(outline) = glyph {
            pens.push([outline.offset.x, outline.offset.y]);
        }
    });
    pens
}

fn one_bar(text: &TextItem) -> OverbarEm {
    let bars = overbars_em(text);
    assert_eq!(bars.len(), 1, "{:?}", text.content);
    bars[0]
}

#[test]
fn an_overbar_over_en_runs_from_its_first_letter_over_both() {
    load_app_fonts();
    let en = item("EN", vec![0..2]);
    let bar = one_bar(&en);
    let pens = pens(&en);
    let baseline = pens[0][1];
    // Starts at the first glyph's pen, ends past the second one's.
    assert!((bar.from[0] * SIZE_PX - pens[0][0]).abs() < 0.01, "{bar:?}");
    assert!(bar.to[0] * SIZE_PX > pens[1][0] + 0.2 * SIZE_PX, "{bar:?}");
    // Level, the export's rise above the baseline the glyphs sit on.
    assert_eq!(bar.from[1], bar.to[1]);
    let rise = baseline - bar.from[1] * SIZE_PX;
    assert!((rise - OVERBAR_RISE_EM * SIZE_PX).abs() < 0.01, "{rise}");
    // Over both letters: twice the bar of one in this monospace face.
    let e = one_bar(&item("EN", vec![0..1]));
    let one = e.to[0] - e.from[0];
    assert!(((bar.to[0] - bar.from[0]) - 2.0 * one).abs() < 1e-3);
}

#[test]
fn a_bar_covers_only_its_own_letters() {
    load_app_fonts();
    let whole = one_bar(&item("AEN", vec![0..3]));
    let tail = one_bar(&item("AEN", vec![1..3]));
    assert!(tail.from[0] > whole.from[0] + 0.1);
    assert!((tail.to[0] - whole.to[0]).abs() < 1e-4);
}

#[test]
fn a_bar_on_the_second_line_sits_one_line_lower() {
    load_app_fonts();
    let first = one_bar(&item("EN\nEN", vec![0..2]));
    let second = one_bar(&item("EN\nEN", vec![3..5]));
    let step = second.from[1] - first.from[1];
    assert!((step - signex_gfx::primitive::text::LINE_HEIGHT_EM).abs() < 1e-3);
    assert!((second.from[0] - first.from[0]).abs() < 1e-4);
}

/// A sheet's label in overbar markup reaches the canvas scene as its letters
/// and one bar line; a plain label adds no line.
#[test]
fn a_sheet_draws_an_overbar_label_as_its_letters_and_one_line() {
    use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
    load_app_fonts();
    let scene_of = |text: &str| {
        let sheet = SchematicSheet {
            labels: vec![Label::new(text, Point { x: 10.0, y: 10.0 }, LabelType::Net)],
            ..Default::default()
        };
        let transform = crate::schematic_runtime::ScreenTransform {
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 4.0,
            device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
        };
        let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
        let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
        crate::schematic_runtime::build_schematic_scene(
            &sheet,
            &transform,
            &colors,
            bounds,
            None,
            Default::default(),
        )
        .expect("the label is drawn")
    };
    let plain = scene_of("EN");
    let barred = scene_of("_~EN~_");
    let texts =
        |scene: &Scene| -> Vec<String> { scene.texts.iter().map(|t| t.content.clone()).collect() };
    assert_eq!(texts(&barred), texts(&plain));
    assert_eq!(barred.texts[0].overbars, vec![0..2]);
    assert!(plain.texts[0].overbars.is_empty());
    assert_eq!(barred.lines.len(), plain.lines.len() + 1);
    let bar = barred.lines.last().expect("the bar");
    assert_eq!(bar.color, barred.texts[0].color);
}

#[test]
fn text_without_an_overbar_adds_no_line() {
    load_app_fonts();
    let scene = Scene {
        texts: vec![item("EN", Vec::new())],
        ..Default::default()
    };
    let mut layouts = OverbarLayouts::default();
    let lines = layouts.sheet_lines(scene).lines;
    assert!(lines.is_empty());
    assert_eq!(layouts.laid_out(), 0);
}

#[test]
fn the_scene_line_is_the_bar_in_world_millimetres_in_the_text_colour() {
    load_app_fonts();
    let text = item("EN", vec![0..2]);
    let bar = one_bar(&text);
    let scene = Scene {
        texts: vec![text.clone()],
        ..Default::default()
    };
    let lines = OverbarLayouts::default().sheet_lines(scene).lines;
    assert_eq!(lines.len(), 1);
    let em_mm = OverbarView::SHEET.em_mm(&text);
    let line = lines[0];
    assert_eq!(line.color, text.color);
    assert!((line.p0[0] - (10.0 + bar.from[0] * em_mm)).abs() < 1e-5);
    assert!((line.p1[0] - (10.0 + bar.to[0] * em_mm)).abs() < 1e-5);
    assert!((line.p0[1] - (20.0 + bar.from[1] * em_mm)).abs() < 1e-5);
    assert!((line.width - OVERBAR_STROKE_EM * em_mm).abs() < 1e-6);
}

#[test]
fn the_bar_turns_with_the_text_and_flips_with_a_y_up_world() {
    load_app_fonts();
    let turned = TextItem {
        rotation: std::f32::consts::FRAC_PI_2,
        ..item("EN", vec![0..2])
    };
    let line = overbar_lines(&turned, &overbars_em(&turned), OverbarView::SHEET)[0];
    // Turned a quarter clockwise on screen: the bar runs down the sheet.
    assert!((line.p0[0] - line.p1[0]).abs() < 1e-5);
    assert!(line.p1[1] > line.p0[1]);

    let y_up = OverbarLayouts::default()
        .y_up_lines(
            Scene {
                texts: vec![turned.clone()],
                ..Default::default()
            },
            4.0,
            TextSizePolicy::UNCLAMPED,
        )
        .lines;
    // The same bar on screen, so it runs up a world whose y runs up.
    assert!(y_up[0].p1[1] < y_up[0].p0[1]);
}

/// A second scene of the same texts, at another zoom or after a redraw, lays
/// no bar out again: the layouts are kept in em.
#[test]
fn a_second_build_lays_no_bar_out_again() {
    load_app_fonts();
    let scene = || Scene {
        texts: vec![item("EN", vec![0..2]), item("_~x", Vec::new())],
        ..Default::default()
    };
    let mut layouts = OverbarLayouts::default();
    let first = layouts.sheet_lines(scene()).lines;
    assert_eq!(layouts.laid_out(), 1);
    let again = layouts.sheet_lines(scene()).lines;
    let zoomed = layouts.y_up_lines(scene(), 9.0, TextSizePolicy::new(2.0, 96.0));
    assert_eq!(layouts.laid_out(), 1, "nothing new was laid out");
    assert_eq!(first, again);
    assert_eq!(zoomed.lines.len(), 1);
    // Another text is laid out once, the first stays cached.
    let other = Scene {
        texts: vec![item("CS", vec![0..2]), item("EN", vec![0..2])],
        ..Default::default()
    };
    layouts.sheet_lines(other);
    assert_eq!(layouts.laid_out(), 2);
}

/// The content scene cache keeps the bars across its rebuilds: a zoom builds
/// the scene again and lays nothing out.
#[test]
fn a_zoom_rebuilds_the_content_scene_without_a_new_layout() {
    use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
    load_app_fonts();
    let sheet = SchematicSheet {
        labels: vec![Label::new(
            "_~EN~_",
            Point { x: 10.0, y: 10.0 },
            LabelType::Net,
        )],
        ..Default::default()
    };
    let colors = signex_types::theme::canvas_colors(signex_types::theme::ThemeId::GraphiteDark);
    let bounds = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(800.0, 600.0));
    let mut cache = crate::schematic_runtime::ContentSceneCache::default();
    for scale in [4.0, 6.0, 9.0] {
        let transform = crate::schematic_runtime::ScreenTransform {
            offset_x: 0.0,
            offset_y: 0.0,
            scale,
            device_px_per_logical_px: signex_types::schematic::UNSCALED_DEVICE_PX_PER_LOGICAL_PX,
        };
        let scene = cache
            .scene_for(
                &sheet,
                &transform,
                &colors,
                bounds,
                None,
                Default::default(),
            )
            .expect("the label is drawn");
        assert_eq!(scene.texts[0].overbars, vec![0..2]);
    }
    assert_eq!(cache.builds(), 3);
    assert_eq!(cache.overbar_layouts().laid_out(), 1);
}

/// The canvas bar spans the same stretch, in em of the text, as the SVG
/// raster export's bar for the same text in the same face (Iosevka): within
/// 0.03 em, one and a half raster pixels at the 60 pt the raster is drawn at.
#[test]
fn the_canvas_bar_spans_what_the_svg_raster_bar_spans() {
    use signex_output::svg::{SvgElement, SvgRenderContext, SvgTextAlign, SvgTextVAlign};
    load_app_fonts();
    const SIZE_PT: f32 = 60.0;
    const LEFT: f32 = 20.0;
    let (width, height) = (400u32, 120u32);
    let page = SvgRenderContext {
        width: width as f32,
        height: height as f32,
        elements: vec![SvgElement::Text {
            x: LEFT,
            y: 20.0,
            font_alias: "F3",
            size_pt: SIZE_PT,
            align: SvgTextAlign::Left,
            v_align: SvgTextVAlign::Top,
            rotation_deg: 0.0,
            fill_rgb: (0.0, 0.0, 0.0),
            text: "_~EN~_".into(),
        }],
        paper: (1.0, 1.0, 1.0),
        unfinished_notes: 0,
        broken_timing: Vec::new(),
        project_faces: Default::default(),
    };
    let rgba = page.rasterize_rgba(width, height).expect("raster");
    let inked = |x: u32, y: u32| rgba[((y * width + x) * 4) as usize] < 128;
    let top = (0..height)
        .find(|&y| (0..width).any(|x| inked(x, y)))
        .expect("ink");
    let row: Vec<u32> = (0..width).filter(|&x| inked(x, top)).collect();
    let svg_from = (row[0] as f32 - LEFT) / SIZE_PT;
    let svg_to = (row[row.len() - 1] as f32 + 1.0 - LEFT) / SIZE_PT;

    // The canvas's default face is the raster's F3.
    let canvas = one_bar(&item("EN", vec![0..2]));
    let tolerance = 0.03;
    assert!(
        (canvas.from[0] - svg_from).abs() < tolerance,
        "{canvas:?} vs {svg_from}"
    );
    assert!(
        (canvas.to[0] - svg_to).abs() < tolerance,
        "{canvas:?} vs {svg_to}"
    );
}
