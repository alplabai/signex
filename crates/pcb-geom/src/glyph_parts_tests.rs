//! #4383: a glyph's parts are counted before it is walked, so a composite
//! glyph that names itself (or fans out) is refused, not followed. The
//! hostile faces are built here, table by table; no font file is added.

use ttf_parser::{Face, GlyphId};

use crate::glyph_parts::glyph_parts;
use crate::{GlyphFault, draw_glyphs};
use signex_types::pcb_text_face::GlyphSource;

/// A composite glyph description naming `parts` in order.
fn composite(parts: &[u16]) -> Vec<u8> {
    let mut data = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, part) in parts.iter().enumerate() {
        let more: u16 = if i + 1 < parts.len() { 0x0020 } else { 0 };
        data.extend_from_slice(&more.to_be_bytes());
        data.extend_from_slice(&part.to_be_bytes());
        data.extend_from_slice(&[0, 0]);
    }
    data
}

/// A simple glyph with no contours.
fn empty_simple() -> Vec<u8> {
    vec![0; 10]
}

/// A face with `glyphs` as its glyph descriptions: head, hhea, maxp, a
/// long loca and the glyf table, nothing else.
fn face_bytes(glyphs: &[Vec<u8>]) -> Vec<u8> {
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for glyph in glyphs {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        glyf.extend_from_slice(glyph);
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
    let mut maxp = 0x0000_5000u32.to_be_bytes().to_vec();
    maxp.extend_from_slice(&(glyphs.len() as u16).to_be_bytes());
    // Records sorted by tag, as the reader looks them up.
    let tables: [(&[u8; 4], Vec<u8>); 5] = [
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    let mut font = 0x0001_0000u32.to_be_bytes().to_vec();
    font.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    font.extend_from_slice(&[0; 6]);
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in &tables {
        font.extend_from_slice(*tag);
        font.extend_from_slice(&[0; 4]);
        font.extend_from_slice(&(offset as u32).to_be_bytes());
        font.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * tables.len() + body.len();
    }
    font.extend_from_slice(&body);
    font
}

#[test]
fn a_composite_is_counted_with_its_parts() {
    let bytes = face_bytes(&[composite(&[1, 1]), empty_simple()]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(glyph_parts(&face, GlyphId(0), 64), Some(3));
    assert_eq!(glyph_parts(&face, GlyphId(1), 64), Some(1));
    assert_eq!(glyph_parts(&face, GlyphId(0), 2), None, "past the bound");
}

/// Glyph 0 names itself twice: followed down, it doubles at every level.
#[test]
fn a_glyph_that_names_itself_is_refused_not_followed() {
    let bytes = face_bytes(&[composite(&[0, 0])]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert_eq!(glyph_parts(&face, GlyphId(0), 64), None);

    let source = GlyphSource {
        content: "A".into(),
        family: "Hostile".into(),
        bold: false,
        italic: false,
        size_mm: 1.0,
    };
    let drawn = draw_glyphs(&bytes, 0, source);
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}
