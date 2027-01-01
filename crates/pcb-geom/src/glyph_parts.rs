//! Whether a glyph may be walked, counted before it is (#4383). A TrueType
//! composite glyph names other glyphs, which may be composites too, and
//! the face reader follows them up to 32 levels deep with no bound on how
//! many it visits, so a crafted project font could make one glyph cost far
//! more than its file size. The parts are counted here first, from the
//! same table bytes the reader uses and read the way it reads them; a
//! glyph past the bound, or one that cannot be read the same way, is not
//! walked. A face with CFF outlines is costed by [`crate::cff_cost`]
//! (#4497); one with CFF2 outlines, or none, is refused, not costed.
//! Layout: the TrueType "glyf" table, composite glyph description.

use ttf_parser::loca;
use ttf_parser::{CFFError, Face, GlyphId, OutlineBuilder, Tag};

use crate::cff_tables::{Cff, CffLayout};
use crate::glyph_lookup::glyph_of;
use crate::truetype_glyphs::GlyphFault;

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

/// The cap height of a face that states none, as a share of its em.
const CAP_HEIGHT_EM: f64 = 0.7;

/// What is read of a face's outlines once, when the face is, not for each
/// string drawn from it (#4497): which kind they are, for CFF ones where
/// the table's parts are, and the cap height. Reading them walks one
/// glyph at most, the "H", within the per-glyph bounds.
#[derive(Debug, Clone)]
pub(crate) struct FaceOutlines {
    kind: OutlineKind,
    /// Font units.
    pub(crate) cap_height: f64,
}

#[derive(Debug, Clone)]
enum OutlineKind {
    TrueType,
    Cff(CffLayout),
}

impl FaceOutlines {
    /// The face's outlines, or why board strings are not drawn from it.
    pub(crate) fn read(face: &Face<'_>) -> Result<Self, GlyphFault> {
        let kind = if TrueType::of(face).is_some() {
            OutlineKind::TrueType
        } else if face.tables().cff.is_some() {
            // The same bytes the reader parsed, else no outlines are drawn.
            let table = reader_table(face, b"CFF ").ok_or(GlyphFault::NoOutlines)?;
            OutlineKind::Cff(CffLayout::parse(table)?)
        } else if reader_table(face, b"CFF2").is_some() {
            return Err(GlyphFault::Cff2Outlines);
        } else {
            return Err(GlyphFault::NoOutlines);
        };
        let mut outlines = FaceOutlines {
            kind,
            cap_height: 0.0,
        };
        // The glyph data is dropped before the height is kept.
        let cap_height = {
            let glyphs = outlines.glyphs(face).ok_or(GlyphFault::NoOutlines)?;
            cap_height_units(face, &glyphs)
        };
        outlines.cap_height = cap_height;
        Ok(outlines)
    }

    /// Whether these are TrueType outlines (not CFF ones).
    pub(crate) fn is_truetype(&self) -> bool {
        matches!(self.kind, OutlineKind::TrueType)
    }

    /// The glyph data of `face`, the face these were read from; nothing is
    /// read again but the reader's own per-face tables.
    pub(crate) fn glyphs<'a>(&'a self, face: &Face<'a>) -> Option<Glyphs<'a>> {
        match &self.kind {
            OutlineKind::TrueType => TrueType::of(face).map(Glyphs::TrueType),
            OutlineKind::Cff(layout) => {
                let table = face.tables().cff?;
                let parts = Cff::view(reader_table(face, b"CFF ")?, layout)?;
                Some(Glyphs::Cff(Box::new(CffGlyphs { table, parts })))
            }
        }
    }
}

/// The face's cap height in font units: the one it states, else the top of
/// its "H" (when it may be walked), else a share of its em.
fn cap_height_units(face: &Face<'_>, glyphs: &Glyphs<'_>) -> f64 {
    let stated = face.capital_height().filter(|h| *h > 0).map(f64::from);
    let of_h = || {
        let id = glyph_of(face, 'H').filter(|id| glyphs.walkable(*id))?;
        let top = glyphs.stated_top(id)?;
        (top > 0).then_some(f64::from(top))
    };
    stated
        .or_else(of_h)
        .unwrap_or(f64::from(face.units_per_em()) * CAP_HEIGHT_EM)
}

/// The face's glyph data, when its outlines are ones this build draws:
/// TrueType ones, walked through the plain glyph table (never a variation
/// of it), or CFF ones, walked through the CFF table. These are the paths
/// counted before a glyph is walked.
pub(crate) enum Glyphs<'a> {
    TrueType(TrueType<'a>),
    Cff(Box<CffGlyphs<'a>>),
}

/// A face's CFF outlines: the reader's table and the parts its walk reads.
pub(crate) struct CffGlyphs<'a> {
    table: ttf_parser::cff::Table<'a>,
    parts: Cff<'a>,
}

impl<'a> Glyphs<'a> {
    /// Whether `id` may be walked within the per-glyph bounds.
    pub(crate) fn walkable(&self, id: GlyphId) -> bool {
        self.cost(id, usize::MAX).is_ok()
    }

    /// What walking `id` costs: [`GlyphFault::TooComplex`] when that is
    /// over `budget` or the glyph's own bounds ([`TrueType::cost`],
    /// [`crate::cff_cost`]), [`GlyphFault::AccentedGlyph`] for a CFF
    /// glyph built from two.
    pub(crate) fn cost(&self, id: GlyphId, budget: usize) -> Result<usize, GlyphFault> {
        match self {
            Glyphs::TrueType(glyphs) => glyphs.cost(id, budget).ok_or(GlyphFault::TooComplex),
            Glyphs::Cff(cff) => crate::cff_cost::cost(&cff.parts, id, budget),
        }
    }

    /// `id`'s outline into `builder`. An empty glyph (a space) draws
    /// nothing, and the reader then gives no box: that is not a fault. A
    /// CFF glyph the reader stops in with an error may have drawn part of
    /// its outline: [`GlyphFault::MalformedOutline`], so the string is not
    /// drawn from it. The TrueType reader gives no box for an empty glyph
    /// and for one it cannot read alike, so there no fault is told apart.
    pub(crate) fn outline(
        &self,
        id: GlyphId,
        builder: &mut dyn OutlineBuilder,
    ) -> Result<(), GlyphFault> {
        match self {
            Glyphs::TrueType(glyphs) => {
                glyphs.table.outline(id, builder);
                Ok(())
            }
            Glyphs::Cff(cff) => match cff.table.outline(id, builder) {
                Ok(_) | Err(CFFError::ZeroBBox) => Ok(()),
                Err(_) => Err(GlyphFault::MalformedOutline),
            },
        }
    }

    /// The top of `id`'s box: as a TrueType description states it, read
    /// without walking the glyph; a CFF glyph is walked for it, so only
    /// one [`Glyphs::walkable`] says may be.
    pub(crate) fn stated_top(&self, id: GlyphId) -> Option<i16> {
        match self {
            Glyphs::TrueType(glyphs) => Some(glyphs.table.bbox(id)?.y_max),
            Glyphs::Cff(cff) => Some(cff.table.outline(id, &mut NoOutline).ok()?.y_max),
        }
    }

    /// The glyph's parts, or `None` when [`TrueType::cost`] says so; a CFF
    /// glyph has none.
    #[cfg(test)]
    pub(crate) fn parts(&self, id: GlyphId, bound: usize) -> Option<usize> {
        match self {
            Glyphs::TrueType(glyphs) => glyphs.parts(id, bound),
            Glyphs::Cff(_) => None,
        }
    }
}

/// An outline drawn nowhere, for a glyph's box.
struct NoOutline;

impl OutlineBuilder for NoOutline {
    fn move_to(&mut self, _: f32, _: f32) {}
    fn line_to(&mut self, _: f32, _: f32) {}
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
    fn close(&mut self) {}
}

/// A face's TrueType glyph data, read from the tables the reader uses.
pub(crate) struct TrueType<'a> {
    glyf: &'a [u8],
    loca: loca::Table<'a>,
    table: ttf_parser::glyf::Table<'a>,
}

impl<'a> TrueType<'a> {
    fn of(face: &Face<'a>) -> Option<Self> {
        // The reader's own glyph table must be there.
        let table = face.tables().glyf?;
        let glyf = reader_table(face, b"glyf")?;
        let format = face.tables().head.index_to_location_format;
        let count = std::num::NonZeroU16::new(face.number_of_glyphs())?;
        let loca = loca::Table::parse(count, format, reader_table(face, b"loca")?)?;
        Some(TrueType { glyf, loca, table })
    }

    /// What walking `id` costs: its parts plus the points its simple parts
    /// declare, or `None` when that is over `budget`, its parts are more
    /// than [`MAX_GLYPH_PARTS`], it is deeper than the reader follows, or
    /// a composite record does not read whole.
    fn cost(&self, id: GlyphId, budget: usize) -> Option<usize> {
        let (parts, points) = self.parts_and_points(id)?;
        let cost = parts.checked_add(points)?;
        (cost <= budget).then_some(cost)
    }

    #[cfg(test)]
    fn parts(&self, id: GlyphId, bound: usize) -> Option<usize> {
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
                // Each queued component is a part to come: past the cap the
                // glyph is refused anyway, so stop before queueing more.
                if parts + stack.len() >= MAX_GLYPH_PARTS {
                    return None;
                }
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
    glyphs.outline(id, builder).is_ok()
}

/// Whether [`outline_glyph_within_bounds`] outlines glyph `id` of `face`.
/// A PDF export hands a project face's glyph out only when it is, so the
/// PDF and its preview leave out the same glyphs (#4410).
pub fn glyph_within_bounds(face: &Face<'_>, id: GlyphId) -> bool {
    bounded_glyphs(face, id).is_some()
}

/// What [`outline_glyph_within_bounds`] walks for glyph `id` of `face`: its
/// parts plus the points its simple parts declare, the charge a board
/// string pays for it; `None` past the bounds, where nothing is walked. A
/// print preview page charges its budget from it before the walk, and
/// charges a glyph past the bounds more than a board string does: the whole
/// per-glyph bound (#4480).
pub fn glyph_cost_within_bounds(face: &Face<'_>, id: GlyphId) -> Option<usize> {
    let max = crate::truetype_glyphs::MAX_GLYPH_POINTS;
    TrueType::of(face)?.cost(id, max)
}

/// The face's glyph data, when glyph `id` of it is within the bounds.
fn bounded_glyphs<'a>(face: &Face<'a>, id: GlyphId) -> Option<Glyphs<'a>> {
    let max = crate::truetype_glyphs::MAX_GLYPH_POINTS;
    TrueType::of(face)
        .filter(|glyphs| glyphs.cost(id, max).is_some())
        .map(Glyphs::TrueType)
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
pub(crate) fn reader_table<'a>(face: &Face<'a>, tag: &[u8; 4]) -> Option<&'a [u8]> {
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
