//! #4383: a glyph's parts are counted before it is walked, from the bytes
//! the face reader uses and read the way it reads them, so a composite
//! glyph that names itself (or fans out) is refused, not followed. The
//! hostile faces are built here, table by table; no font file is added.

use ttf_parser::{Face, GlyphId};

use crate::glyph_parts::Glyphs;
use crate::{GlyphFault, draw_glyphs};
use signex_types::pcb_text_face::GlyphSource;

/// Composite flags: x and y offsets as bytes, more components.
const XY_BYTES: u16 = 0x0002;
const MORE: u16 = 0x0020;

/// A composite glyph description naming `parts` in order, each with byte
/// x and y offsets.
fn composite(parts: &[u16]) -> Vec<u8> {
    let records: Vec<(u16, u16, Vec<u8>)> = (parts.iter())
        .map(|part| (XY_BYTES, *part, vec![0, 0]))
        .collect();
    composite_of(&records)
}

/// A composite description from raw records: flags (MORE is set on all
/// but the last), glyph and the bytes after them.
fn composite_of(records: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut data = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, (flags, part, tail)) in records.iter().enumerate() {
        let more = if i + 1 < records.len() { MORE } else { 0 };
        data.extend_from_slice(&(flags | more).to_be_bytes());
        data.extend_from_slice(&part.to_be_bytes());
        data.extend_from_slice(tail);
    }
    data
}

/// A simple glyph with no contours.
fn empty_simple() -> Vec<u8> {
    vec![0; 10]
}

/// The glyf and long loca tables of `glyphs`.
fn glyf_loca(glyphs: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let (mut glyf, mut loca) = (Vec::new(), Vec::new());
    for glyph in glyphs {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        glyf.extend_from_slice(glyph);
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    (glyf, loca)
}

/// head, hhea and maxp for `count` glyphs and a long loca.
fn base_tables(count: usize) -> Vec<([u8; 4], Vec<u8>)> {
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
    let mut maxp = 0x0000_5000u32.to_be_bytes().to_vec();
    maxp.extend_from_slice(&(count as u16).to_be_bytes());
    vec![(*b"head", head), (*b"hhea", hhea), (*b"maxp", maxp)]
}

/// A font file of `tables`, its records in the order given.
fn font_of(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut font = 0x0001_0000u32.to_be_bytes().to_vec();
    font.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    font.extend_from_slice(&[0; 6]);
    let start = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in tables {
        font.extend_from_slice(tag);
        font.extend_from_slice(&[0; 4]);
        font.extend_from_slice(&((start + body.len()) as u32).to_be_bytes());
        font.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    font.extend_from_slice(&body);
    font
}

/// A face with `glyphs` as its glyph descriptions, records sorted by tag.
fn face_bytes(glyphs: &[Vec<u8>]) -> Vec<u8> {
    let (glyf, loca) = glyf_loca(glyphs);
    let mut tables = base_tables(glyphs.len());
    tables.insert(0, (*b"glyf", glyf));
    tables.insert(3, (*b"loca", loca));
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

#[test]
fn a_composite_is_counted_with_its_parts() {
    let bytes = face_bytes(&[composite(&[1, 1]), empty_simple()]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let glyphs = Glyphs::of(&face).expect("TrueType outlines");
    assert_eq!(glyphs.parts(GlyphId(0), 64), Some(3));
    assert_eq!(glyphs.parts(GlyphId(1), 64), Some(1));
    assert_eq!(glyphs.parts(GlyphId(0), 2), None, "past the bound");
}

/// Offsets that are not x and y values are not read by the reader, so
/// the record ends after its glyph: three parts, not a misread record.
#[test]
fn records_are_read_as_the_reader_reads_them() {
    let records = [(0, 1, Vec::new()), (XY_BYTES | 0x0001, 1, vec![0; 4])];
    let bytes = face_bytes(&[composite_of(&records), empty_simple()]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let glyphs = Glyphs::of(&face).expect("TrueType outlines");
    assert_eq!(glyphs.parts(GlyphId(0), 64), Some(3));
}

/// Glyph 0 names itself twice: followed down, it doubles at every level.
#[test]
fn a_glyph_that_names_itself_is_refused_not_followed() {
    let bytes = face_bytes(&[composite(&[0, 0])]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let glyphs = Glyphs::of(&face).expect("TrueType outlines");
    assert_eq!(glyphs.parts(GlyphId(0), 64), None);
    let drawn = draw_glyphs(&bytes, 0, source("A"));
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}

/// Two glyph tables: the reader takes the last record, and so does the
/// count, so a harmless first table hides nothing.
#[test]
fn the_count_reads_the_table_the_reader_reads() {
    let (benign, _) = glyf_loca(&[empty_simple()]);
    let (hostile, loca) = glyf_loca(&[composite(&[0, 0])]);
    let mut tables = vec![(*b"glyf", benign), (*b"glyf", hostile)];
    tables.extend(base_tables(1));
    tables.push((*b"loca", loca));
    let bytes = font_of(&tables);
    let drawn = draw_glyphs(&bytes, 0, source("A"));
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}

/// A glyph is charged its parts and the points its simple parts declare,
/// before it is walked: one declaring more than the budget is refused.
#[test]
fn a_glyph_is_charged_its_declared_points_before_it_is_walked() {
    let mut simple = vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    simple.extend_from_slice(&59_999u16.to_be_bytes());
    let bytes = face_bytes(&[composite(&[1, 1]), simple]);
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    let glyphs = Glyphs::of(&face).expect("TrueType outlines");
    assert_eq!(glyphs.cost(GlyphId(1), usize::MAX), Some(60_001));
    assert_eq!(glyphs.cost(GlyphId(0), usize::MAX), Some(120_003));
    assert_eq!(glyphs.cost(GlyphId(0), 120_002), None);
    let drawn = draw_glyphs(&bytes, 0, source("A"));
    assert_eq!(drawn.err(), Some(GlyphFault::TooComplex));
}

/// A face with no TrueType outlines is not drawn from, nor costed.
#[test]
fn a_face_without_truetype_outlines_is_refused() {
    let bytes = font_of(&base_tables(1));
    let face = Face::parse(&bytes, 0).expect("the built face parses");
    assert!(Glyphs::of(&face).is_none());
    let drawn = draw_glyphs(&bytes, 0, source("A"));
    assert_eq!(drawn.err(), Some(GlyphFault::NotTrueType));
}
