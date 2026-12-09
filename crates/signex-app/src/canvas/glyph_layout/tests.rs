use signex_gfx::primitive::text::{TextHAlign, TextVAlign};

use super::*;
use crate::layout_probe::load_app_fonts;

fn item(content: &str) -> TextItem {
    TextItem {
        content: content.to_string(),
        size_mm: 1.27,
        color: [1.0; 4],
        rotation: std::f32::consts::FRAC_PI_2,
        ..Default::default()
    }
}

fn meshes(layout: TextLayout, text: &TextItem) -> Arc<[LaidGlyph]> {
    match layout {
        TextLayout::Meshes(glyphs) => glyphs,
        TextLayout::Canvas => panic!("{:?} went to the canvas", text.content),
    }
}

/// The pens of the outlines the CPU path draws for `text` at `size_px`.
fn cpu_pens(text: &TextItem, size_px: f32) -> Vec<[f32; 2]> {
    let mut pens = Vec::new();
    canvas_text(text, text.content.clone(), size_px).visit_glyphs(|glyph| {
        if let Glyph::Outline(outline) = glyph {
            pens.push([outline.offset.x, outline.offset.y]);
        }
    });
    pens
}

/// The largest distance between the layout scaled to `size_px` and the CPU's.
fn deviation(text: &TextItem, glyphs: &[LaidGlyph], size_px: f32) -> f32 {
    let expected = cpu_pens(text, size_px);
    assert_eq!(glyphs.len(), expected.len(), "{text:?} at {size_px}");
    glyphs
        .iter()
        .zip(expected)
        .flat_map(|(glyph, pen)| [0, 1].map(|i| (glyph.pen_em[i] * size_px - pen[i]).abs()))
        .fold(0.0, f32::max)
}

/// Drawn from bundled faces: must be meshes.
const BUNDLED: [&str; 8] = [
    "VCC_3V3",
    "R1 10k 1%",
    // Roboto kerns AV, To and Te; the umlaut is what turns kerning on.
    "AVÄ ToTe",
    "Zażółć éñü",
    "Ωμ ±5%",
    "Привет",
    "A\nBBB\nCC",
    "two words\nx",
];

/// Drawn from whatever the system has, or with combining marks: the canvas may
/// take them, but a mesh must be right.
const ANY_FACE: [&str; 5] = ["電源", "שלום", "x\u{0323}\u{0302}y", "a\tb", "ok 😀"];

#[test]
fn a_layout_scaled_to_a_size_is_the_layout_at_that_size() {
    load_app_fonts();
    let mut layouts = GlyphLayouts::default();
    for content in BUNDLED.into_iter().chain(ANY_FACE) {
        for family in [None, Some("Roboto")] {
            for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                for (h_align, v_align) in [
                    (TextHAlign::Left, TextVAlign::Top),
                    (TextHAlign::Center, TextVAlign::Center),
                    (TextHAlign::Right, TextVAlign::Bottom),
                ] {
                    let text = TextItem {
                        family: family.map(Arc::from),
                        bold,
                        italic,
                        h_align,
                        v_align,
                        ..item(content)
                    };
                    let layout = layouts.layout(&text);
                    // Roboto has no bundled italic.
                    let bundled = BUNDLED.contains(&content) && !(family.is_some() && italic);
                    if !bundled && matches!(layout, TextLayout::Canvas) {
                        continue;
                    }
                    let glyphs = meshes(layout, &text);
                    for size_px in [5.0, 13.3, 31.7, 100.0, 128.0] {
                        let off = deviation(&text, &glyphs, size_px);
                        assert!(off < 1.0e-3, "{off} px: {text:?} at {size_px}");
                    }
                    // At the atlas limit one step of an f32 is 1e-3 px.
                    let off = deviation(&text, &glyphs, 1024.0);
                    assert!(off < 1.0e-2, "{off} px: {text:?} at 1024");
                }
            }
        }
    }
}

#[test]
fn pens_that_do_not_double_with_the_size_are_not_linear() {
    let pens = [[1.5, 64.0], [33.25, 64.0]];
    let doubled = [[3.0, 128.0], [66.5, 128.0]];
    assert!(is_linear(&pens, &doubled));
    assert!(is_linear(&[], &[]));
    // A mark 0.3 em to the left, added as 0.3 px at both sizes.
    assert!(!is_linear(&[[1.2, 64.0]], &[[2.7, 128.0]]));
    assert!(!is_linear(&[[1.5, 63.5]], &[[3.0, 127.5]]));
    assert!(!is_linear(&pens, &doubled[..1]));
    assert!(!is_linear(&[[f32::NAN, 0.0]], &[[f32::NAN, 0.0]]));
}

#[test]
fn the_glyph_key_and_layout_do_not_vary_with_zoom_size_or_position() {
    load_app_fonts();
    let mut layouts = GlyphLayouts::default();
    // Iosevka's advance is half an em, but the pens differ in every glyph.
    let text = item("lllllll");
    let glyphs = meshes(layouts.layout(&text), &text);
    assert_eq!(glyphs.len(), 7);
    assert!(glyphs.iter().all(|glyph| glyph.key == glyphs[0].key));
    assert!(
        glyphs
            .iter()
            .all(|glyph| Arc::ptr_eq(&glyph.outline, &glyphs[0].outline))
    );
    assert!(glyphs[1].pen_em[0] > glyphs[0].pen_em[0]);

    let elsewhere = TextItem {
        size_mm: 17.3,
        position: [12.34, -5.6],
        rotation: 0.61,
        color: [0.5; 4],
        ..text.clone()
    };
    let same = meshes(layouts.layout(&elsewhere), &elsewhere);
    assert!(Arc::ptr_eq(&glyphs, &same));
    // Another text, and a fresh cache.
    for (mut cache, content) in [(layouts, "xl"), (GlyphLayouts::default(), "x l")] {
        let text = item(content);
        let there = meshes(cache.layout(&text), &text);
        let last = there.last().map(|glyph| glyph.key);
        assert_eq!(last, Some(glyphs[0].key));
    }
}

#[test]
fn every_field_a_layout_depends_on_is_in_its_key() {
    load_app_fonts();
    let mut layouts = GlyphLayouts::default();
    let plain = item("AB");
    let variants = [
        plain.clone(),
        item("AC"),
        TextItem {
            family: Some(Arc::from("Roboto")),
            ..plain.clone()
        },
        TextItem {
            bold: true,
            ..plain.clone()
        },
        TextItem {
            italic: true,
            ..plain.clone()
        },
        TextItem {
            h_align: TextHAlign::Right,
            ..plain.clone()
        },
        TextItem {
            v_align: TextVAlign::Bottom,
            ..plain.clone()
        },
    ];
    for _ in 0..2 {
        for text in &variants {
            meshes(layouts.layout(text), text);
        }
        assert_eq!(layouts.len, variants.len());
    }
}

#[test]
fn a_full_cache_is_emptied() {
    load_app_fonts();
    assert_eq!(GlyphLayouts::default().limit, 4096);
    let mut layouts = GlyphLayouts::with_limit(3);
    let held = item("A");
    let glyphs = meshes(layouts.layout(&held), &held);
    for (content, len) in [("B", 2), ("C", 3), ("C", 3), ("D", 1), ("E", 2)] {
        layouts.layout(&item(content));
        assert_eq!(layouts.len, len, "{content}");
        assert!(layouts.outlines.len() <= len, "{content}");
    }
    // What a caller holds outlives the reset; asked again, it is made again.
    let again = meshes(layouts.layout(&held), &held);
    assert!(!Arc::ptr_eq(&glyphs, &again));
    assert_eq!(glyphs[0].key, again[0].key);
}

#[test]
fn a_newly_loaded_font_empties_the_cache() {
    load_app_fonts();
    let mut layouts = GlyphLayouts::default();
    let (first, loaded) = (Version::default(), live_version());
    assert_ne!(first, loaded);
    layouts.use_fonts(first);
    layouts.layout(&item("A"));
    layouts.use_fonts(first);
    assert_eq!(layouts.len, 1);
    layouts.use_fonts(loaded);
    assert_eq!(layouts.len, 0);
}

fn live_version() -> Version {
    iced::advanced::graphics::text::font_system()
        .read()
        .expect("font system")
        .version()
}

/// Glyph-local: y down, the pen on the baseline, [`REF_EM_PX`] to the em.
#[test]
fn an_outline_stands_on_the_baseline_at_the_reference_size() {
    load_app_fonts();
    let text = item("H");
    let glyphs = meshes(GlyphLayouts::default().layout(&text), &text);
    let outline = &glyphs[0].outline;
    assert!(matches!(outline.first(), Some(OutlineCommand::MoveTo(_))));
    assert!(matches!(outline.last(), Some(OutlineCommand::Close)));
    let ys: Vec<f32> = outline
        .iter()
        .filter_map(|command| match *command {
            OutlineCommand::MoveTo([_, y]) | OutlineCommand::LineTo([_, y]) => Some(y),
            _ => None,
        })
        .collect();
    let (top, bottom) = ys
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &y| (lo.min(y), hi.max(y)));
    let cap_px = signex_types::font::mm_per_em(None) * REF_EM_PX;
    assert!((top + cap_px).abs() < 1.0, "{top} against -{cap_px}");
    assert!(bottom.abs() < 1.0, "{bottom}");
}

#[test]
fn an_empty_text_has_no_glyphs() {
    load_app_fonts();
    let text = item("");
    assert!(meshes(GlyphLayouts::default().layout(&text), &text).is_empty());
}
