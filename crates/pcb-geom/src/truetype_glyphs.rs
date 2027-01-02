//! A board string's TrueType glyphs (#4383), from a face's TrueType or CFF
//! outlines (#4497): its content laid out in the
//! face its family names, each glyph's contours flattened to rings within
//! [`GLYPH_TOLERANCE_MM`] and filled under the non-zero rule, so a counter
//! is a hole. Rules: `docs/PCB_TOOLS.md`, "Fonts and inverted strings".
//!
//! The caller reads the face's bytes and passes them in; nothing here reads
//! a file. The glyphs are kept in the text's own frame, laid out as stroke
//! text is: the cap height centred on the anchor, the line centred along
//! it, so where the string sits, its turn and its side are applied when it
//! is placed ([`crate::board_text_shape`]).

use std::fmt;

use signex_types::pcb::Point;
use signex_types::pcb_text_face::{
    DrawnGlyphs, GlyphMiss, GlyphRegion, GlyphSource, MAX_NAMED_MISSING_CHARS, named_characters,
};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::glyph_lookup::glyph_of;
use crate::glyph_parts::FaceOutlines;
use crate::region::{Polygon, fill_rings};
use crate::units::{GeomError, PointNm, mm_to_nm, nm_to_mm};

/// How far a flattened curve may lie from the true one, mm.
pub const GLYPH_TOLERANCE_MM: f64 = 0.001;

/// The most lines one curve is cut into.
const MAX_CURVE_STEPS: f64 = 64.0;

/// The most characters one string is drawn from in a face. A project font
/// is untrusted and the glyphs are drawn on the update thread, so the work
/// is bounded, not only the file's size.
const MAX_GLYPH_CHARS: usize = 512;

/// The most outline points one string's glyphs may give; the fill's work
/// grows with them. It also bounds one glyph's cost
/// (`glyph_cost_within_bounds`), so a print preview charges a glyph past
/// it this much (#4480).
pub const MAX_GLYPH_POINTS: usize = 50_000;

/// The most outline points all of one board's strings may give in one
/// pass: past it, the strings left draw in the stroke font. A print preview
/// page walks at most as many from project faces (#4480).
pub const MAX_BOARD_GLYPH_POINTS: usize = 400_000;

/// Why a face drew no glyphs.
#[derive(Debug, Clone, PartialEq)]
pub enum GlyphFault {
    /// The bytes are no font the reader knows.
    NotAFont,
    /// The font has no outlines board strings are drawn from: neither
    /// TrueType nor CFF ones (#4497).
    NoOutlines,
    /// The font's outlines are CFF2 ones, which board strings are not
    /// drawn from yet.
    Cff2Outlines,
    /// The font's CFF table has a DICT, or FDSelect ranges, past what the
    /// face reader may read again for each string or glyph
    /// ([`crate::cff_tables`]).
    CffTooLarge,
    /// A glyph of the string is built from two others (a CFF `seac`, an
    /// accented letter), which board strings are not drawn from yet.
    AccentedGlyph,
    /// The face reader stopped in a glyph of the string with an error, so
    /// its outline may be cut short (a CFF glyph; #4497).
    MalformedOutline,
    /// The text, at its size, does not fit the board's geometry.
    Unrepresentable(GeomError),
    /// The string is longer, or its glyphs have more outline points, than
    /// a board string is drawn from.
    TooComplex,
    /// The face has no glyph for these characters of the string, listed
    /// as [`GlyphMiss::MissingCharacters`] keeps them.
    ///
    /// [`GlyphMiss::MissingCharacters`]: signex_types::pcb_text_face::GlyphMiss::MissingCharacters
    MissingCharacters(Vec<char>),
}

impl fmt::Display for GlyphFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GlyphFault::NotAFont => f.write_str("the file is not a font this build reads"),
            GlyphFault::NoOutlines => f.write_str("the font has no TrueType or CFF outlines"),
            GlyphFault::Cff2Outlines => f.write_str("CFF2 outlines are not drawn yet"),
            GlyphFault::CffTooLarge => {
                f.write_str("the font's CFF tables are larger than board text reads")
            }
            GlyphFault::AccentedGlyph => f.write_str(
                "the font builds an accented glyph from two others, which is not drawn yet",
            ),
            GlyphFault::MalformedOutline => {
                f.write_str("a glyph's outline in the font does not read to its end")
            }
            GlyphFault::Unrepresentable(e) => write!(f, "{e}"),
            GlyphFault::TooComplex => f.write_str("the string or its glyphs are too large to draw"),
            GlyphFault::MissingCharacters(chars) => {
                write!(f, "the font lacks {}", named_characters(chars))
            }
        }
    }
}

impl From<GeomError> for GlyphFault {
    fn from(e: GeomError) -> Self {
        GlyphFault::Unrepresentable(e)
    }
}

/// The glyphs `source` asks for, drawn from the face at `face_index` of
/// `font`'s bytes. A face that lacks a character of the string draws none
/// of it and says so ([`GlyphMiss::MissingCharacters`]): the whole string
/// is then stroke text, never a missing-glyph box or a gap. A space only
/// moves the pen. Kerning is not applied.
pub fn draw_glyphs(
    font: &[u8],
    face_index: u32,
    source: GlyphSource,
) -> Result<DrawnGlyphs, GlyphFault> {
    draw_glyphs_counted(font, face_index, source, MAX_GLYPH_POINTS).0
}

/// [`draw_glyphs`] walking at most `max_points` outline points (and never
/// more than [`MAX_GLYPH_POINTS`]), with the points it is charged (#4581):
/// what a board's strings are charged against [`MAX_BOARD_GLYPH_POINTS`],
/// for the work done, not the points the filled regions keep.
///
/// | The draw | Charged |
/// |---|---|
/// | drawn | the points it walked |
/// | a face that does not read (not a font, no outlines, CFF2, a CFF table past its bounds) | 0: a board reads a face once |
/// | a character the face lacks (drawn as a miss) | 0 |
/// | any other refusal | [`glyph_charge`] |
pub fn draw_glyphs_counted(
    font: &[u8],
    face_index: u32,
    source: GlyphSource,
    max_points: usize,
) -> (Result<DrawnGlyphs, GlyphFault>, usize) {
    // One string: its face's outlines are read for it. A board's strings
    // share one read per face ([`crate::FaceBytes`]).
    let Some(face) = crate::font_face::parse_face(font, face_index) else {
        return (Err(GlyphFault::NotAFont), 0);
    };
    let outlines = match FaceOutlines::read(&face) {
        Ok(outlines) => outlines,
        Err(fault) => return (Err(fault), 0),
    };
    match draw_in(&face, &outlines, source.clone(), max_points) {
        Ok((glyphs, points)) => (Ok(glyphs), points),
        Err(GlyphFault::MissingCharacters(chars)) => {
            let missed = DrawnGlyphs::missed(source, GlyphMiss::MissingCharacters(chars));
            (Ok(missed), 0)
        }
        Err(fault) => {
            let charged = glyph_charge(&fault, max_points);
            (Err(fault), charged)
        }
    }
}

/// The outline points a string refused with `fault`, drawn within
/// `max_points`, is charged. Refused before any glyph was walked (bytes
/// that are no font, a character the face lacks, no outlines, CFF2, a CFF
/// table past its bounds): 0. Any other refusal may have walked up to its bound, or was
/// refused before the walk by a test the walk would also fail (a string
/// longer than a board string is drawn from, a size that does not fit):
/// the whole bound, `max_points` but at most [`MAX_GLYPH_POINTS`].
pub fn glyph_charge(fault: &GlyphFault, max_points: usize) -> usize {
    match fault {
        GlyphFault::NotAFont
        | GlyphFault::MissingCharacters(_)
        | GlyphFault::NoOutlines
        | GlyphFault::Cff2Outlines
        | GlyphFault::CffTooLarge => 0,
        _ => max_points.min(MAX_GLYPH_POINTS),
    }
}

/// [`draw_glyphs`] giving at most `max_points` outline points (and never
/// more than [`MAX_GLYPH_POINTS`]), with the points it gave: a board's
/// strings share one budget per pass. `face` is parsed by the caller, once
/// for all its strings of the pass (#4545); `outlines` were read from it.
pub(crate) fn draw_glyphs_within(
    face: &Face<'_>,
    outlines: &FaceOutlines,
    source: GlyphSource,
    max_points: usize,
) -> Result<(DrawnGlyphs, usize), GlyphFault> {
    draw_in(face, outlines, source, max_points)
}

fn draw_in(
    face: &Face<'_>,
    outlines: &FaceOutlines,
    source: GlyphSource,
    max_points: usize,
) -> Result<(DrawnGlyphs, usize), GlyphFault> {
    let max_points = max_points.min(MAX_GLYPH_POINTS);
    let glyphs = outlines.glyphs(face).ok_or(GlyphFault::NoOutlines)?;
    // The cap height was worked out once, with the face: a string walks
    // only its own glyphs, each checked first.
    let scale = source.size_mm / outlines.cap_height;
    if !(scale.is_finite() && scale > 0.0) {
        return Err(GeomError::Unrepresentable("text.size").into());
    }
    if source.content.chars().count() > MAX_GLYPH_CHARS {
        return Err(GlyphFault::TooComplex);
    }
    let lacking = missing_characters(face, &source.content);
    if !lacking.is_empty() {
        return Err(GlyphFault::MissingCharacters(lacking));
    }
    let mut rings = Rings::new(GLYPH_TOLERANCE_MM / scale, max_points);
    // Each glyph is charged its parts and declared points before it is
    // walked; the flattened points are bounded as they are made.
    let mut charged = 0usize;
    for glyph in source.content.chars() {
        let id = glyph_of(face, glyph).unwrap_or(GlyphId(0));
        charged += glyphs.cost(id, max_points - charged)?;
        glyphs.outline(id, &mut rings)?;
        rings.end_glyph(f64::from(face.glyph_hor_advance(id).unwrap_or(0)));
        if rings.points > max_points {
            return Err(GlyphFault::TooComplex);
        }
    }
    let points = charged.max(rings.points);
    let width_mm = rings.pen * scale;
    let (start, half) = (-width_mm / 2.0, source.size_mm / 2.0);
    let to_frame = |(x, y): (f64, f64)| -> Result<PointNm, GeomError> {
        // Font y is up from the baseline; the text's own y is down, with
        // the cap height centred on the anchor, as stroke text is laid out.
        Ok(PointNm::new(
            mm_to_nm(start + x * scale, "glyph.x")?,
            mm_to_nm(half - y * scale, "glyph.y")?,
        ))
    };
    let placed: Vec<Vec<PointNm>> = (rings.done.into_iter())
        .map(|ring| ring.into_iter().map(to_frame).collect())
        .collect::<Result<_, _>>()?;
    let regions = fill_rings(&placed).iter().map(region_mm).collect();
    let glyphs = DrawnGlyphs {
        drawn_for: source,
        regions,
        width_mm,
        // The caller names the face it handed in.
        drawn_from: None,
        miss: None,
    };
    Ok((glyphs, points))
}

/// The distinct characters of `content` the face has no glyph for, in
/// order: at most one more than a message names.
fn missing_characters(face: &Face<'_>, content: &str) -> Vec<char> {
    let mut lacking = Vec::new();
    for c in content.chars() {
        if glyph_of(face, c).is_none_or(|id| id.0 == 0) && !lacking.contains(&c) {
            lacking.push(c);
            if lacking.len() > MAX_NAMED_MISSING_CHARS {
                break;
            }
        }
    }
    lacking
}

/// A filled glyph area, nm in the text's frame, as the mm the board holds.
fn region_mm(polygon: &Polygon) -> GlyphRegion {
    let ring = |points: &[PointNm]| -> Vec<Point> {
        (points.iter())
            .map(|p| Point::new(nm_to_mm(p.x), nm_to_mm(p.y)))
            .collect()
    };
    GlyphRegion {
        outline: ring(&polygon.outer),
        holes: polygon.holes.iter().map(|hole| ring(hole)).collect(),
    }
}

/// The rings a face's outlines draw, font units, each glyph shifted by the
/// pen; curves cut into lines within the tolerance.
struct Rings {
    tolerance: f64,
    pen: f64,
    at: (f64, f64),
    ring: Vec<(f64, f64)>,
    done: Vec<Vec<(f64, f64)>>,
    /// Points given so far; past `limit` no more are kept.
    points: usize,
    limit: usize,
}

impl Rings {
    fn new(tolerance: f64, limit: usize) -> Self {
        Rings {
            tolerance,
            pen: 0.0,
            at: (0.0, 0.0),
            ring: Vec::new(),
            done: Vec::new(),
            points: 0,
            limit,
        }
    }

    fn end_ring(&mut self) {
        let ring = std::mem::take(&mut self.ring);
        if ring.len() >= 3 {
            self.done.push(ring);
        }
    }

    fn end_glyph(&mut self, advance: f64) {
        self.end_ring();
        self.pen += advance;
    }

    fn push(&mut self, x: f64, y: f64) {
        self.at = (x, y);
        self.points += 1;
        if self.points <= self.limit {
            self.ring.push((x + self.pen, y));
        }
    }

    /// Lines enough that a curve whose control polygon bends by `bend`
    /// strays at most the tolerance, at the error share `share` of it.
    fn steps(&self, bend: f64, share: f64) -> usize {
        let steps = (share * bend / self.tolerance).sqrt().ceil();
        steps.clamp(1.0, MAX_CURVE_STEPS) as usize
    }
}

fn bend(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1)
}

impl OutlineBuilder for Rings {
    fn move_to(&mut self, x: f32, y: f32) {
        self.end_ring();
        self.push(f64::from(x), f64::from(y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(f64::from(x), f64::from(y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        // Past the bound nothing more is flattened; the string is refused.
        if self.points > self.limit {
            return;
        }
        let (p0, p1) = (self.at, (f64::from(x1), f64::from(y1)));
        let p2 = (f64::from(x), f64::from(y));
        let n = self.steps(bend(p0, p1, p2), 0.25);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let at = |a: f64, b: f64, c: f64| u * u * a + 2.0 * u * t * b + t * t * c;
            self.push(at(p0.0, p1.0, p2.0), at(p0.1, p1.1, p2.1));
        }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        if self.points > self.limit {
            return;
        }
        let p0 = self.at;
        let (p1, p2) = (
            (f64::from(x1), f64::from(y1)),
            (f64::from(x2), f64::from(y2)),
        );
        let p3 = (f64::from(x), f64::from(y));
        let n = self.steps(bend(p0, p1, p2).max(bend(p1, p2, p3)), 0.75);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let at = |a: f64, b: f64, c: f64, d: f64| {
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            self.push(at(p0.0, p1.0, p2.0, p3.0), at(p0.1, p1.1, p2.1, p3.1));
        }
    }

    fn close(&mut self) {
        self.end_ring();
    }
}

#[cfg(test)]
#[path = "truetype_glyphs_tests.rs"]
mod tests;
