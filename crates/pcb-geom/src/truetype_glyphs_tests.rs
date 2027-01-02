//! #4383: a TrueType face's glyphs, filled under the non-zero rule, laid
//! out as stroke text is: cap height centred on the anchor, the line
//! centred along it. The face is one the app already ships; no font is
//! added for the tests.

use signex_types::pcb_text_face::{
    DrawnGlyphs, GlyphMiss, GlyphSource, MAX_NAMED_MISSING_CHARS, named_characters,
};

use super::*;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn source(content: &str, size_mm: f64) -> GlyphSource {
    GlyphSource {
        content: content.into(),
        family: "Roboto".into(),
        bold: false,
        italic: false,
        size_mm,
    }
}

fn drawn(content: &str, size_mm: f64) -> DrawnGlyphs {
    draw_glyphs(ROBOTO, 0, source(content, size_mm)).expect("the face draws")
}

#[test]
fn probe_a_character_the_font_lacks_is_reported() {
    let glyphs = drawn("A\u{4E2D}", 1.0);
    assert!(
        glyphs.miss.is_some(),
        "regions {} (\"A\" alone has {}), nothing says a character is missing",
        glyphs.regions.len(),
        drawn("A", 1.0).regions.len()
    );
}

fn bounds(glyphs: &DrawnGlyphs) -> (f64, f64, f64, f64) {
    let points = glyphs.regions.iter().flat_map(|r| r.outline.iter());
    points.fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    )
}

/// An "O" is one area with its counter cut out; an "I" has none.
#[test]
fn a_counter_is_a_hole() {
    let o = drawn("O", 2.0);
    assert_eq!(o.regions.len(), 1, "{o:?}");
    assert_eq!(o.regions[0].holes.len(), 1, "{o:?}");
    let i = drawn("I", 2.0);
    assert_eq!(i.regions.len(), 1);
    assert!(i.regions[0].holes.is_empty());
}

/// An "H" reaches from the cap height to the baseline, centred on the
/// anchor as stroke text is: y from -size/2 to +size/2.
#[test]
fn the_cap_height_is_the_size_centred_on_the_anchor() {
    let size = 3.0;
    let (_, top, _, bottom) = bounds(&drawn("H", size));
    assert!((top + size / 2.0).abs() < 0.01, "top {top}");
    assert!((bottom - size / 2.0).abs() < 0.01, "baseline {bottom}");
}

/// The line is centred along the anchor and lies within its advance; the
/// glyphs are what was asked for.
#[test]
fn the_line_is_centred_within_its_advance() {
    let glyphs = drawn("HH", 2.0);
    let (left, _, right, _) = bounds(&glyphs);
    let half = glyphs.width_mm / 2.0;
    assert!(glyphs.width_mm > 0.0);
    assert!(left >= -half && right <= half, "{left} {right} {half}");
    assert!(
        left < 0.0 && right > 0.0,
        "around the anchor: {left} {right}"
    );
    assert_eq!(glyphs.drawn_for, source("HH", 2.0));
}

/// A space moves the pen and draws nothing.
#[test]
fn a_space_draws_nothing_but_has_width() {
    let glyphs = drawn("  ", 2.0);
    assert!(glyphs.regions.is_empty());
    assert!(glyphs.width_mm > 0.0);
}

/// Bytes that are no font draw nothing and say so.
#[test]
fn bytes_that_are_no_font_are_refused() {
    let refused = draw_glyphs(b"not a font", 0, source("A", 1.0));
    assert_eq!(refused, Err(GlyphFault::NotAFont));
}

/// A face without a glyph for a character draws none of the string and
/// names what it lacks: each once, one more than a message names.
#[test]
fn the_characters_a_face_lacks_are_listed_once_and_bounded() {
    let glyphs = drawn("A\u{4E2D}B\u{4E2D}", 1.0);
    assert!(glyphs.regions.is_empty(), "no box, no gap");
    assert_eq!(
        glyphs.miss,
        Some(GlyphMiss::MissingCharacters(vec!['\u{4E2D}']))
    );
    let many: String = ('\u{4E00}'..'\u{4E20}').collect();
    let Some(GlyphMiss::MissingCharacters(chars)) = drawn(&many, 1.0).miss else {
        panic!("refused for what it lacks");
    };
    assert_eq!(chars.len(), MAX_NAMED_MISSING_CHARS + 1);
    let named = named_characters(&chars);
    assert!(
        named.contains("U+4E07") && !named.contains("U+4E08"),
        "{named}"
    );
    assert!(named.ends_with("..."), "{named}");
}

/// Curves are cut fine enough: an "O" drawn twice as large has more
/// corners, not the same few scaled up.
#[test]
fn curves_follow_the_tolerance() {
    let corners = |size| -> usize {
        let o = drawn("O", size);
        o.regions[0].outline.len() + o.regions[0].holes[0].len()
    };
    assert!(
        corners(8.0) > corners(0.5),
        "{} {}",
        corners(8.0),
        corners(0.5)
    );
}

/// A board's strings share one budget: a string drawn within what is left
/// says how much it used, and one past it is refused.
#[test]
fn a_string_is_drawn_within_the_budget_left() {
    let face = crate::font_face::parse_face(ROBOTO, 0).expect("a font");
    let outlines = FaceOutlines::read(&face).expect("TrueType outlines");
    let within = |budget| draw_glyphs_within(&face, &outlines, source("OO", 1.0), budget);
    let (_, used) = within(10_000).expect("drawn");
    assert!(used > 0);
    let refused = within(used - 1);
    assert_eq!(refused.err(), Some(GlyphFault::TooComplex));
}

/// A project font is untrusted and drawn on the update thread: a string
/// past the bound is refused, and its glyphs fall back to the stroke font.
#[test]
fn a_string_past_the_bound_is_refused() {
    let long = "O".repeat(MAX_GLYPH_CHARS + 1);
    let refused = draw_glyphs(ROBOTO, 0, source(&long, 1.0));
    assert_eq!(refused.err(), Some(GlyphFault::TooComplex));
    let points = "O".repeat(MAX_GLYPH_CHARS);
    let refused = draw_glyphs(ROBOTO, 0, source(&points, 400.0));
    assert_eq!(
        refused.err(),
        Some(GlyphFault::TooComplex),
        "too many points"
    );
}

/// #4581: a counted draw gives the glyphs [`draw_glyphs`] gives and the
/// points it walked, which are at least the points its regions keep; a
/// string lacking a character is a miss, charged nothing.
#[test]
fn a_counted_draw_says_the_points_it_walked() {
    let (glyphs, walked) = draw_glyphs_counted(ROBOTO, 0, source("OO", 1.0), MAX_GLYPH_POINTS);
    let glyphs = glyphs.expect("drawn");
    assert_eq!(glyphs, drawn("OO", 1.0));
    let kept: usize = (glyphs.regions.iter())
        .map(|r| r.outline.len() + r.holes.iter().map(Vec::len).sum::<usize>())
        .sum();
    assert!(walked >= kept, "walked {walked}, kept {kept}");
    let (missed, charged) =
        draw_glyphs_counted(ROBOTO, 0, source("O\u{4E2D}", 1.0), MAX_GLYPH_POINTS);
    let missed = missed.expect("a miss is drawn as one");
    assert!(missed.miss.is_some() && missed.regions.is_empty());
    assert_eq!(charged, 0);
}

/// A counted draw refused past the points it is given, or for a string
/// too long, is charged all it was given; bytes that are no font, nothing.
#[test]
fn a_refused_counted_draw_is_charged_its_bound() {
    let (_, walked) = draw_glyphs_counted(ROBOTO, 0, source("OO", 1.0), MAX_GLYPH_POINTS);
    let (refused, charged) = draw_glyphs_counted(ROBOTO, 0, source("OO", 1.0), walked - 1);
    assert_eq!(
        (refused.err(), charged),
        (Some(GlyphFault::TooComplex), walked - 1)
    );
    let long = "O".repeat(MAX_GLYPH_CHARS + 1);
    let (refused, charged) = draw_glyphs_counted(ROBOTO, 0, source(&long, 1.0), usize::MAX);
    assert_eq!(
        (refused.err(), charged),
        (Some(GlyphFault::TooComplex), MAX_GLYPH_POINTS)
    );
    let (refused, charged) = draw_glyphs_counted(b"not a font", 0, source("O", 1.0), 100);
    assert_eq!((refused.err(), charged), (Some(GlyphFault::NotAFont), 0));
}

/// Each refusal is charged as the board charges it: nothing when no glyph
/// was walked, else the whole bound, at most [`MAX_GLYPH_POINTS`].
#[test]
fn each_refusal_is_charged_by_its_kind() {
    let none = [
        GlyphFault::NotAFont,
        GlyphFault::MissingCharacters(vec!['x']),
        GlyphFault::NoOutlines,
        GlyphFault::Cff2Outlines,
        GlyphFault::CffTooLarge,
    ];
    for fault in none {
        assert_eq!(glyph_charge(&fault, 1000), 0, "{fault:?}");
    }
    let whole = [
        GlyphFault::AccentedGlyph,
        GlyphFault::MalformedOutline,
        GlyphFault::Unrepresentable(GeomError::Unrepresentable("text.size")),
        GlyphFault::TooComplex,
    ];
    for fault in whole {
        assert_eq!(glyph_charge(&fault, 1000), 1000, "{fault:?}");
        assert_eq!(
            glyph_charge(&fault, usize::MAX),
            MAX_GLYPH_POINTS,
            "{fault:?}"
        );
    }
}
