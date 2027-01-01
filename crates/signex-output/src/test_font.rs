//! Small TrueType fonts the tests build (#4410): a few glyphs and the tables
//! a face needs to parse, plus edits to a font's table records that make a
//! damaged copy of a real one.

use ttf_parser::Tag;

use crate::pdf::subset::assemble;

/// A simple glyph of one contour and one point, padded to 20 bytes.
pub(crate) const SIMPLE: [u8; 20] = [
    0, 1, // one contour
    0, 0, 0, 0, 0, 0, 0, 0, // box
    0, 0, // the contour ends at point 0
    0, 0, // no instructions
    1, // the point is on the curve, x and y are words
    0, 0, 0, 0, // x, y
    0, // padding
];

/// A composite glyph of the components `gids`, in order.
pub(crate) fn composite(gids: &[u16]) -> Vec<u8> {
    let mut glyph = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0];
    for (i, gid) in gids.iter().enumerate() {
        // Word arguments that are x/y offsets; more components but last.
        let more = if i + 1 < gids.len() { 0x0020 } else { 0 };
        glyph.extend_from_slice(&(0x0003u16 | more).to_be_bytes());
        glyph.extend_from_slice(&gid.to_be_bytes());
        glyph.extend_from_slice(&[0, 0, 0, 0]);
    }
    glyph
}

/// A `cmap` table mapping each character of `map` to its glyph: one
/// Windows Unicode subtable of format 4, a segment per character.
pub(crate) fn cmap_table(map: &[(char, u16)]) -> (Tag, Vec<u8>) {
    let mut codes: Vec<(u16, u16)> = (map.iter())
        .map(|&(ch, gid)| (u16::try_from(u32::from(ch)).expect("a BMP character"), gid))
        .collect();
    codes.sort();
    codes.push((0xFFFF, 0));
    let segments = u16::try_from(codes.len()).expect("a segment count");
    let selector = segments.ilog2() as u16;
    let range = 2 * (1u16 << selector);
    let mut sub: Vec<u16> = vec![4, 16 + 8 * segments, 0, 2 * segments];
    sub.extend([range, selector, 2 * segments - range]);
    sub.extend(codes.iter().map(|&(code, _)| code));
    sub.push(0);
    sub.extend(codes.iter().map(|&(code, _)| code));
    // The last segment maps 0xFFFF to glyph 0.
    sub.extend(codes.iter().map(|&(code, gid)| match code {
        0xFFFF => 1,
        _ => gid.wrapping_sub(code),
    }));
    sub.extend(codes.iter().map(|_| 0));
    let mut table: Vec<u8> = [0u16, 1, 3, 1]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect();
    table.extend_from_slice(&12u32.to_be_bytes());
    table.extend(sub.into_iter().flat_map(u16::to_be_bytes));
    (Tag::from_bytes(b"cmap"), table)
}

/// A font of `glyphs` (glyph 0 first; an empty one draws nothing) with
/// the tables `extra` adds. Long `loca` offsets, 1000 units per em, every
/// glyph 500 units wide.
pub(crate) fn font(glyphs: &[&[u8]], extra: Vec<(Tag, Vec<u8>)>) -> Vec<u8> {
    let count = u16::try_from(glyphs.len()).expect("a glyph count");
    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), Vec::new(), Vec::new());
    for glyph in glyphs {
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        glyf.extend_from_slice(glyph);
        glyf.resize(glyf.len().next_multiple_of(4), 0);
        hmtx.extend_from_slice(&500u16.to_be_bytes());
        hmtx.extend_from_slice(&0i16.to_be_bytes());
    }
    loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
    let mut head = vec![0u8; 54];
    head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
    hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
    hhea[34..36].copy_from_slice(&count.to_be_bytes());
    let mut maxp = 0x0000_5000u32.to_be_bytes().to_vec();
    maxp.extend_from_slice(&count.to_be_bytes());
    let tag = |name: &[u8; 4]| Tag::from_bytes(name);
    let mut tables = vec![
        (tag(b"glyf"), glyf),
        (tag(b"head"), head),
        (tag(b"hhea"), hhea),
        (tag(b"hmtx"), hmtx),
        (tag(b"loca"), loca),
        (tag(b"maxp"), maxp),
    ];
    tables.extend(extra);
    tables.sort_by_key(|(tag, _)| tag.0);
    assemble(&tables)
}

/// A `name` table of `records`, each a name id and the text, written as
/// Windows Unicode (UTF-16BE) in US English.
pub(crate) fn name_table(records: &[(u16, &str)]) -> (Tag, Vec<u8>) {
    let count = u16::try_from(records.len()).expect("a record count");
    let mut storage: Vec<u8> = Vec::new();
    let mut table = Vec::new();
    table.extend_from_slice(&0u16.to_be_bytes());
    table.extend_from_slice(&count.to_be_bytes());
    table.extend_from_slice(&(6 + 12 * count).to_be_bytes());
    for (name_id, text) in records {
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for field in [3, 1, 0x0409, *name_id] {
            table.extend_from_slice(&u16::to_be_bytes(field));
        }
        table.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        table.extend_from_slice(&(storage.len() as u16).to_be_bytes());
        storage.extend_from_slice(&bytes);
    }
    table.extend_from_slice(&storage);
    (Tag::from_bytes(b"name"), table)
}

/// Where the record of the table `tag` is in `font`'s directory.
pub(crate) fn record(font: &[u8], tag: &[u8; 4]) -> usize {
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&at| &font[at..at + 4] == tag)
        .expect("the table")
}

/// The offset and length the record of `tag` gives.
pub(crate) fn span(font: &[u8], tag: &[u8; 4]) -> (u32, u32) {
    let at = record(font, tag);
    let word = |from: usize| u32::from_be_bytes(font[from..from + 4].try_into().expect("a word"));
    (word(at + 8), word(at + 12))
}

/// `font` with the record of `tag` pointing at `offset`, `length` bytes.
pub(crate) fn respanned(font: &[u8], tag: &[u8; 4], offset: u32, length: u32) -> Vec<u8> {
    let at = record(font, tag);
    let mut out = font.to_vec();
    out[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
    out[at + 12..at + 16].copy_from_slice(&length.to_be_bytes());
    out
}
