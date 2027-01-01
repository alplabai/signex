//! #4535: a symbol font, whose only Windows character map is the symbol
//! one, is looked up at U+F000 plus a character's code; a face with a
//! Unicode map is read through it as before.

use signex_types::pcb_text_face::{GlyphMiss, GlyphSource};
use ttf_parser::{Face, GlyphId};

use super::glyph_of;
use crate::glyph_parts_tests::{base_tables, empty_simple, font_of, glyf_loca};
use crate::truetype_glyphs::draw_glyphs;

/// The Unicode and symbol encodings of the Windows platform.
const UNICODE: u16 = 1;
const SYMBOL: u16 = 0;

/// A simple glyph: one 100 unit square from the origin.
fn square() -> Vec<u8> {
    let header: [i16; 5] = [1, 0, 0, 100, 100];
    let mut glyph: Vec<u8> = header.iter().flat_map(|v| v.to_be_bytes()).collect();
    // The last point's index, no instructions, four points on the curve.
    glyph.extend_from_slice(&3u16.to_be_bytes());
    glyph.extend_from_slice(&0u16.to_be_bytes());
    glyph.extend_from_slice(&[1; 4]);
    let deltas: [i16; 8] = [0, 100, 0, -100, 0, 0, 100, 0];
    glyph.extend(deltas.iter().flat_map(|v| v.to_be_bytes()));
    glyph
}

/// A cmap table of Windows subtables of format 4, each mapping one code
/// to one glyph: `(encoding, code, glyph)`.
fn cmap_with(subtables: &[(u16, u16, u16)]) -> ([u8; 4], Vec<u8>) {
    let count = subtables.len() as u16;
    let mut words: Vec<u16> = vec![0, count];
    for (i, (encoding, _, _)) in subtables.iter().enumerate() {
        // Each record: platform 3, its encoding, its subtable's offset.
        let offset = 4 + 8 * u32::from(count) + 32 * i as u32;
        words.extend([3, *encoding, (offset >> 16) as u16, offset as u16]);
    }
    for (_, code, id) in subtables {
        // Format, length, language, segCountX2, searchRange, entrySelector,
        // rangeShift; then end codes, the pad, start codes, id deltas and
        // id range offsets, the last segment the 0xFFFF terminator.
        words.extend([4, 32, 0, 4, 4, 1, 0]);
        let delta = id.wrapping_sub(*code);
        words.extend([*code, 0xFFFF, 0, *code, 0xFFFF, delta, 1, 0, 0]);
    }
    let bytes = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    (*b"cmap", bytes)
}

/// A face whose glyph 1 is [`square`] and glyph 2 empty, its character map
/// of `subtables` ([`cmap_with`]).
fn face_with(subtables: &[(u16, u16, u16)]) -> Vec<u8> {
    let (glyf, loca) = glyf_loca(&[empty_simple(), square(), empty_simple()]);
    let mut tables = vec![cmap_with(subtables), (*b"glyf", glyf)];
    let mut base = base_tables(3);
    base.insert(2, (*b"loca", loca));
    tables.extend(base);
    font_of(&tables)
}

fn source(content: &str) -> GlyphSource {
    GlyphSource {
        content: content.into(),
        family: "Built".into(),
        bold: false,
        italic: false,
        size_mm: 1.0,
    }
}

/// A symbol font keeps "!" at U+F021: it is drawn from that glyph.
#[test]
fn a_symbol_fonts_character_is_found_at_f000_plus_its_code() {
    let bytes = face_with(&[(SYMBOL, 0xF021, 1)]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(glyph_of(&face, '!'), Some(GlyphId(1)));
    let drawn = draw_glyphs(&bytes, 0, source("!")).expect("drawn from the face");
    assert!(!drawn.regions.is_empty(), "the square is drawn");
}

/// A character the symbol map holds no glyph for, or one past U+00FF, is
/// still missing.
#[test]
fn a_symbol_font_still_lacks_a_character_it_does_not_map() {
    let bytes = face_with(&[(SYMBOL, 0xF021, 1)]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(glyph_of(&face, 'A'), None);
    assert_eq!(glyph_of(&face, '\u{3a9}'), None, "past U+00FF");
    // A missing character is a miss the string keeps, not a fault.
    let drawn = draw_glyphs(&bytes, 0, source("A")).expect("a miss, not a fault");
    assert_eq!(drawn.miss, Some(GlyphMiss::MissingCharacters(vec!['A'])));
    assert!(drawn.regions.is_empty());
}

/// A face with a Unicode map and a symbol map reads the Unicode one: "!"
/// is its glyph 2 there, not the symbol map's glyph 1.
#[test]
fn a_face_with_a_unicode_map_is_read_through_it() {
    let bytes = face_with(&[(SYMBOL, 0xF021, 1), (UNICODE, 0x21, 2)]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(glyph_of(&face, '!'), Some(GlyphId(2)));
    let unicode_only = face_with(&[(UNICODE, 0x41, 1)]);
    let face = Face::parse(&unicode_only, 0).expect("the built face parses");
    assert_eq!(
        glyph_of(&face, '!'),
        None,
        "no fall back to the symbol code"
    );
}
