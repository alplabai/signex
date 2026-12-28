//! Whether a glyph may be walked, counted before it is (#4383). A TrueType
//! composite glyph names other glyphs, which may be composites too, and
//! the face reader follows them up to 32 levels deep with no bound on how
//! many it visits, so a crafted project font could make one glyph cost far
//! more than its file size. The parts are counted here first, from the
//! same table bytes the reader uses and read the way it reads them; a
//! glyph past the bound, or one that cannot be read the same way, is not
//! walked. Only faces with TrueType outlines are drawn: other outline
//! kinds are refused, not costed. Layout: the TrueType "glyf" table,
//! composite glyph description.

use ttf_parser::loca;
use ttf_parser::{Face, GlyphId, Tag};

/// The most parts (a glyph and the components it names) one glyph may
/// have.
pub(crate) const MAX_GLYPH_PARTS: usize = 64;

/// The deepest a composite glyph is followed, as the face reader does.
const MAX_DEPTH: usize = 32;

/// Composite flags, as the face reader tests them.
const ARGS_ARE_WORDS: u16 = 0x0001;
const ARGS_ARE_XY_VALUES: u16 = 0x0002;
const HAS_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const HAS_X_Y_SCALE: u16 = 0x0040;
const HAS_TWO_BY_TWO: u16 = 0x0080;

/// The face's glyph data, when its outlines are TrueType ones this build
/// draws; `None` for any other face, which board strings do not draw from.
pub(crate) struct Glyphs<'a> {
    glyf: &'a [u8],
    loca: loca::Table<'a>,
}

impl<'a> Glyphs<'a> {
    pub(crate) fn of(face: &Face<'a>) -> Option<Self> {
        // The reader's own glyph table must be there: no other outlines.
        face.tables().glyf?;
        let glyf = reader_table(face, b"glyf")?;
        let format = face.tables().head.index_to_location_format;
        let count = std::num::NonZeroU16::new(face.number_of_glyphs())?;
        let loca = loca::Table::parse(count, format, reader_table(face, b"loca")?)?;
        Some(Glyphs { glyf, loca })
    }

    /// Whether `id` may be walked: its parts, followed down, are at most
    /// [`MAX_GLYPH_PARTS`], no deeper than the reader follows, and each
    /// composite record reads whole.
    pub(crate) fn walkable(&self, id: GlyphId) -> bool {
        self.parts(id, MAX_GLYPH_PARTS).is_some()
    }

    /// The glyph's parts, or `None` past `bound` or unreadable.
    pub(crate) fn parts(&self, id: GlyphId, bound: usize) -> Option<usize> {
        let mut parts = 0usize;
        let mut stack = vec![(id, 0usize)];
        while let Some((glyph, depth)) = stack.pop() {
            parts += 1;
            if parts > bound || depth > MAX_DEPTH {
                return None;
            }
            // A glyph with no description draws nothing, as the reader has it.
            let Some(data) = self.data(glyph) else {
                continue;
            };
            if data.len() < 10 || i16::from_be_bytes([data[0], data[1]]) >= 0 {
                continue;
            }
            let mut at = 10;
            loop {
                let flags = read_u16(data, at)?;
                stack.push((GlyphId(read_u16(data, at + 2)?), depth + 1));
                at += 4 + component_tail(flags);
                if at > data.len() {
                    return None;
                }
                if flags & MORE_COMPONENTS == 0 {
                    break;
                }
            }
        }
        Some(parts)
    }

    fn data(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        let range = self.loca.glyph_range(glyph)?;
        self.glyf.get(range)
    }
}

/// The bytes of one composite record after its flags and glyph, in the
/// order and under the flags the reader reads them.
fn component_tail(flags: u16) -> usize {
    let args = match (flags & ARGS_ARE_XY_VALUES != 0, flags & ARGS_ARE_WORDS != 0) {
        (false, _) => 0,
        (true, true) => 4,
        (true, false) => 2,
    };
    let transform = if flags & HAS_TWO_BY_TWO != 0 {
        8
    } else if flags & HAS_X_Y_SCALE != 0 {
        4
    } else if flags & HAS_SCALE != 0 {
        2
    } else {
        0
    };
    args + transform
}

/// A table's bytes as the face reader takes them: the last record with the
/// tag wins.
fn reader_table<'a>(face: &Face<'a>, tag: &[u8; 4]) -> Option<&'a [u8]> {
    let raw = face.raw_face();
    let tag = Tag::from_bytes(tag);
    let record = (raw.table_records.into_iter())
        .fold(None, |found, r| if r.tag == tag { Some(r) } else { found })?;
    let start = usize::try_from(record.offset).ok()?;
    let end = start.checked_add(usize::try_from(record.length).ok()?)?;
    raw.data.get(start..end)
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}
