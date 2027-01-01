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
/// Glyphs are walked through the plain glyph table (never a variation of
/// it), the path that is counted here.
pub(crate) struct Glyphs<'a> {
    glyf: &'a [u8],
    loca: loca::Table<'a>,
    table: ttf_parser::glyf::Table<'a>,
}

impl<'a> Glyphs<'a> {
    pub(crate) fn of(face: &Face<'a>) -> Option<Self> {
        // The reader's own glyph table must be there: no other outlines.
        let table = face.tables().glyf?;
        let glyf = reader_table(face, b"glyf")?;
        let format = face.tables().head.index_to_location_format;
        let count = std::num::NonZeroU16::new(face.number_of_glyphs())?;
        let loca = loca::Table::parse(count, format, reader_table(face, b"loca")?)?;
        Some(Glyphs { glyf, loca, table })
    }

    /// Whether `id` may be walked within the per-glyph bounds.
    pub(crate) fn walkable(&self, id: GlyphId) -> bool {
        self.cost(id, usize::MAX).is_some()
    }

    /// What walking `id` costs: its parts plus the points its simple parts
    /// declare, or `None` when that is over `budget`, its parts are more
    /// than [`MAX_GLYPH_PARTS`], it is deeper than the reader follows, or
    /// a composite record does not read whole.
    pub(crate) fn cost(&self, id: GlyphId, budget: usize) -> Option<usize> {
        let (parts, points) = self.parts_and_points(id)?;
        let cost = parts.checked_add(points)?;
        (cost <= budget).then_some(cost)
    }

    /// `id`'s outline into `builder`, through the plain glyph table.
    pub(crate) fn outline(&self, id: GlyphId, builder: &mut dyn ttf_parser::OutlineBuilder) {
        self.table.outline(id, builder);
    }

    /// The top of `id`'s box as its description states it, read without
    /// walking the glyph.
    pub(crate) fn stated_top(&self, id: GlyphId) -> Option<i16> {
        Some(self.table.bbox(id)?.y_max)
    }

    /// The glyph's parts, or `None` when [`Glyphs::cost`] says so.
    #[cfg(test)]
    pub(crate) fn parts(&self, id: GlyphId, bound: usize) -> Option<usize> {
        let (parts, _) = self.parts_and_points(id)?;
        (parts <= bound).then_some(parts)
    }

    fn parts_and_points(&self, id: GlyphId) -> Option<(usize, usize)> {
        let (mut parts, mut points) = (0usize, 0usize);
        let mut stack = vec![(id, 0usize)];
        while let Some((glyph, depth)) = stack.pop() {
            parts += 1;
            if parts > MAX_GLYPH_PARTS || depth > MAX_DEPTH {
                return None;
            }
            // A glyph with no description draws nothing, as the reader has it.
            let Some(data) = self.data(glyph) else {
                continue;
            };
            if data.len() < 10 {
                continue;
            }
            let contours = i16::from_be_bytes([data[0], data[1]]);
            if contours > 0 {
                points += declared_points(data, contours as usize)?;
                continue;
            }
            if contours == 0 {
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
        Some((parts, points))
    }

    fn data(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        let range = self.loca.glyph_range(glyph)?;
        self.glyf.get(range)
    }
}

/// Outline glyph `id` of `face` into `builder` within the bounds board
/// strings keep to (TrueType outlines, at most [`MAX_GLYPH_PARTS`] parts
/// and `MAX_GLYPH_POINTS` points), through the plain glyph table that is
/// costed; false, with nothing outlined, past them. Anything else that
/// outlines a project font file's glyphs (the schematic export, #4410)
/// goes through here.
pub fn outline_glyph_within_bounds(
    face: &Face<'_>,
    id: GlyphId,
    builder: &mut dyn ttf_parser::OutlineBuilder,
) -> bool {
    let Some(glyphs) = bounded_glyphs(face, id) else {
        return false;
    };
    glyphs.outline(id, builder);
    true
}

/// Whether [`outline_glyph_within_bounds`] outlines glyph `id` of `face`.
/// A PDF export hands a project face's glyph out only when it is, so the
/// PDF and its preview leave out the same glyphs (#4410).
pub fn glyph_within_bounds(face: &Face<'_>, id: GlyphId) -> bool {
    bounded_glyphs(face, id).is_some()
}

/// The face's glyph data, when glyph `id` of it is within the bounds.
fn bounded_glyphs<'a>(face: &Face<'a>, id: GlyphId) -> Option<Glyphs<'a>> {
    let max = crate::truetype_glyphs::MAX_GLYPH_POINTS;
    Glyphs::of(face).filter(|glyphs| glyphs.cost(id, max).is_some())
}

/// The points a simple glyph of `contours` contours declares: its last
/// contour's end point plus one.
fn declared_points(data: &[u8], contours: usize) -> Option<usize> {
    let last = read_u16(data, 10 + 2 * (contours - 1))?;
    Some(usize::from(last) + 1)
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
