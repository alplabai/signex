//! How much work a glyph's outline is before it is walked (#4383). A
//! TrueType composite glyph names other glyphs, which may be composites
//! too, and the face reader follows them up to 32 levels deep with no
//! bound on how many it visits, so a crafted project font could make one
//! glyph cost far more than its file size. The parts are counted here
//! first, from the face's own tables, and a glyph past the bound is not
//! walked. Layout: the TrueType "glyf" table, composite glyph description.

use ttf_parser::head::IndexToLocationFormat;
use ttf_parser::loca;
use ttf_parser::{Face, GlyphId, Tag};

/// The deepest a composite glyph is followed, as the face reader does.
const MAX_DEPTH: usize = 32;

/// Composite flags: two-word arguments, a scale, an x and y scale, a 2 by 2
/// transform, and more components after this one.
const ARGS_ARE_WORDS: u16 = 0x0001;
const HAS_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const HAS_X_Y_SCALE: u16 = 0x0040;
const HAS_TWO_BY_TWO: u16 = 0x0080;

/// The glyph's parts (itself and every component it names, followed
/// down), or `None` when they are more than `bound`, deeper than the
/// reader follows, or a composite record is cut short. A face with no "glyf" table (an outline font of another
/// kind) has no composites: its glyphs are one part each.
pub(crate) fn glyph_parts(face: &Face<'_>, id: GlyphId, bound: usize) -> Option<usize> {
    let Some(glyphs) = Glyphs::of(face) else {
        return Some(1);
    };
    let mut parts = 0usize;
    let mut stack = vec![(id, 0usize)];
    while let Some((glyph, depth)) = stack.pop() {
        parts += 1;
        if parts > bound || depth > MAX_DEPTH {
            return None;
        }
        // A glyph with no description draws nothing, as the reader has it.
        let Some(data) = glyphs.data(glyph) else {
            continue;
        };
        if data.len() < 10 || i16::from_be_bytes([data[0], data[1]]) >= 0 {
            continue;
        }
        let mut at = 10;
        loop {
            let flags = read_u16(data, at)?;
            let part = GlyphId(read_u16(data, at + 2)?);
            stack.push((part, depth + 1));
            at += 4 + if flags & ARGS_ARE_WORDS != 0 { 4 } else { 2 };
            at += if flags & HAS_SCALE != 0 {
                2
            } else if flags & HAS_X_Y_SCALE != 0 {
                4
            } else if flags & HAS_TWO_BY_TWO != 0 {
                8
            } else {
                0
            };
            if flags & MORE_COMPONENTS == 0 {
                break;
            }
        }
    }
    Some(parts)
}

/// A face's glyph data, by glyph.
struct Glyphs<'a> {
    glyf: &'a [u8],
    loca: loca::Table<'a>,
}

impl<'a> Glyphs<'a> {
    fn of(face: &Face<'a>) -> Option<Self> {
        let raw = face.raw_face();
        let glyf = raw.table(Tag::from_bytes(b"glyf"))?;
        let format: IndexToLocationFormat = face.tables().head.index_to_location_format;
        let count = std::num::NonZeroU16::new(face.number_of_glyphs())?;
        let loca = loca::Table::parse(count, format, raw.table(Tag::from_bytes(b"loca"))?)?;
        Some(Glyphs { glyf, loca })
    }

    /// The glyph's description; `None` for a glyph with no outline.
    fn data(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        let range = self.loca.glyph_range(glyph)?;
        self.glyf.get(range)
    }
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}
