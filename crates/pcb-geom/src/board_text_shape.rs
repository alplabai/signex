//! What a board string puts on its layer (#4383): the strokes of the
//! board's stroke font, as before; or filled areas, when its TrueType
//! glyphs are drawn ([`signex_types::pcb::BoardText::glyphs`]) or it is
//! inverted. The canvas, the fabrication files, the board print, the 3D
//! view and the copper the check measures all read this one answer. Rules:
//! `docs/PCB_TOOLS.md`, "Fonts and inverted strings".
//!
//! A string whose family is set but whose glyphs are not drawn (the family
//! is not found, or not read yet) is written in the stroke font, as before.
//! An inverted string is a box around the text, grown by its margin, with
//! the glyphs or the pen's strokes cut out.

use signex_types::pcb::BoardText;
use signex_types::pcb_text_face::{BoardTextFace, DrawnGlyphs, board_text_size_mm};
use signex_types::schematic::HAlign;

use crate::drawn_copper::pen_strokes;
use crate::graphic::board_text_placement;
use crate::rect::RectNm;
use crate::region::{Polygon, difference, union};
use crate::shape::Shape;
use crate::stroke_font::{stroke_text_width_mm, text_stroke_width_mm, text_strokes};
use crate::text::{TextPlacement, justified_centre};
use crate::units::{GeomError, MAX_ABS_NM, NM_PER_MM, PointNm, mm_to_nm, nm_to_mm};

/// Points a full turn of a pen stroke's round end is cut into, in an
/// inverted stroke string's cut-outs.
const PEN_ARC_STEPS: usize = 32;

/// A board string's ink, in board nm.
#[derive(Debug, Clone, PartialEq)]
pub enum BoardTextInk {
    /// Stroke text: the polylines the pen writes, `pen_mm` wide.
    Strokes {
        strokes: Vec<Vec<PointNm>>,
        pen_mm: f64,
    },
    /// Filled areas: TrueType glyphs, or an inverted box.
    Filled(Vec<Polygon>),
}

impl BoardTextInk {
    /// Whether the string is drawn as filled areas.
    pub fn is_filled(&self) -> bool {
        matches!(self, BoardTextInk::Filled(_))
    }

    /// The bounds of the ink, the pen's width included; None for no ink.
    pub fn bounds(&self) -> Option<RectNm> {
        match self {
            BoardTextInk::Strokes { strokes, pen_mm } => {
                let pen = mm_to_nm(pen_mm / 2.0, "text.pen").unwrap_or(0).abs();
                RectNm::bounding(strokes.iter().flatten().copied()).map(|b| b.inflate(pen))
            }
            BoardTextInk::Filled(areas) => ink_bounds(areas),
        }
    }
}

/// `text`'s ink as the board holds it. Refuses a string the geometry
/// cannot hold, as [`text_strokes`] does, and an inverted margin out of
/// its bounds. A blank string has no ink, inverted or not: every output
/// reads that here, not by a check of its own.
pub fn board_text_ink(text: &BoardText) -> Result<BoardTextInk, GeomError> {
    if text.text.trim().is_empty() {
        return Ok(BoardTextInk::Filled(Vec::new()));
    }
    if let Some(refused) = board_text_refusal(text) {
        return Err(refused);
    }
    let size = board_text_size_mm(text.font_size);
    let at = board_text_placement(text)?;
    let line = TextLine {
        content: &text.text,
        face: &text.face,
        glyphs: text.glyphs(),
        size_mm: size,
        justify: HAlign::Center,
    };
    text_ink(&line, &at)
}

/// A line of text as a board string or a footprint's designator or comment
/// holds it.
#[derive(Debug, Clone, Copy)]
pub struct TextLine<'a> {
    pub content: &'a str,
    pub face: &'a BoardTextFace,
    /// Its glyphs, when drawn for what it holds now.
    pub glyphs: Option<&'a DrawnGlyphs>,
    /// The cap height, mm.
    pub size_mm: f64,
    pub justify: HAlign,
}

/// `line`'s ink placed at `at`: the one shape every reader of a board
/// string or footprint text draws, writes and checks.
pub fn text_ink(line: &TextLine<'_>, at: &TextPlacement) -> Result<BoardTextInk, GeomError> {
    let size = line.size_mm;
    let pen = text_stroke_width_mm(size);
    // The ink in the text's frame, centred on the anchor, the span its
    // justification places, and an inverted line's knockout box.
    let (ink, span_mm, boxed) = match line.glyphs {
        _ if line.face.inverted => {
            let knockout = inverted_knockout(line)?;
            (knockout.ink, knockout.span_mm, Some(knockout.boxed))
        }
        Some(glyphs) => (glyph_areas(glyphs)?, glyphs.width_mm, None),
        None => {
            return Ok(BoardTextInk::Strokes {
                strokes: text_strokes(line.content, at, size, line.justify)?,
                pen_mm: pen,
            });
        }
    };
    let centre = TextPlacement {
        anchor: justified_centre(at, line.justify, span_mm)?,
        ..*at
    };
    let Some(boxed) = boxed else {
        return Ok(BoardTextInk::Filled(placed(&ink, &centre)?));
    };
    // With margin 0 a solid glyph fills its box, and the cut is empty: the
    // line then draws nothing, as the source's knockout does. Ink outside a
    // saved box smaller than it is not drawn: only the box is.
    let cut = difference(&[Polygon::new(boxed.corners().to_vec(), Vec::new())], &ink);
    Ok(BoardTextInk::Filled(placed(&cut, &centre)?))
}

/// An inverted line's ink and knockout box in the text's frame, and the
/// span its justification places.
struct Knockout {
    ink: Vec<Polygon>,
    boxed: RectNm,
    span_mm: f64,
}

/// The one knockout rule (#4383, #4541, #4585): the box an inverted line's
/// ink is cut from, in the text's frame. Its reach is the TrueType ink's
/// [`glyph_reach`], or the stroke ink's bounds joined with the pen's line.
/// A saved box ([`BoardTextFace::inverted_box`]) is that size, centred on
/// the ink's bounds (the reach's, with no ink); else the reach grown by the
/// margin. The turn and mirror are the text's, applied as it is placed.
fn inverted_knockout(line: &TextLine<'_>) -> Result<Knockout, GeomError> {
    let size = line.size_mm;
    let (ink, reach, span_mm) = match line.glyphs {
        Some(glyphs) => {
            let ink = glyph_areas(glyphs)?;
            let reach = glyph_reach(line.content, &ink, glyphs.width_mm, size)?;
            (ink, reach, glyphs.width_mm)
        }
        None => {
            let ink = stroke_areas(line.content, size)?;
            let width = stroke_text_width_mm(line.content, size);
            let spanned = line_box(width + text_stroke_width_mm(size), size)?;
            let reach = ink_bounds(&ink).map_or(spanned, |inked| spanned.union(&inked));
            (ink, reach, width)
        }
    };
    let boxed = match line.face.inverted_box {
        Some(saved) => {
            let around = ink_bounds(&ink).unwrap_or(reach);
            let centre = PointNm::new(
                around.min.x / 2 + around.max.x / 2,
                around.min.y / 2 + around.max.y / 2,
            );
            RectNm::around(
                centre,
                mm_to_nm(saved.width / 2.0, "text.inverted_box")?.abs(),
                mm_to_nm(saved.height / 2.0, "text.inverted_box")?.abs(),
            )
        }
        None => {
            let margin = line.face.inverted_margin_mm(size);
            reach.inflate(mm_to_nm(margin, "text.inverted_margin")?)
        }
    };
    Ok(Knockout {
        ink,
        boxed,
        span_mm,
    })
}

/// The box an inverted string's knockout fills, as a turned rectangle on
/// the board: what the index keeps for it, so a pick lands where the
/// knockout is drawn (#4541). For a TrueType string, and for a stroke one
/// with a saved box (#4585); None for a blank string, one that is not
/// inverted, and a stroke one that grows its box by the margin.
pub(crate) fn inverted_glyph_rect(text: &BoardText) -> Result<Option<Shape>, GeomError> {
    let line = TextLine {
        content: &text.text,
        face: &text.face,
        glyphs: text.glyphs(),
        size_mm: board_text_size_mm(text.font_size),
        justify: HAlign::Center,
    };
    if !has_knockout_rect(&line) {
        return Ok(None);
    }
    knockout_rect(&line, &board_text_placement(text)?)
}

/// Whether `line`'s knockout box is its own rule's, not the margin grown
/// round a stroke estimate: inverted, not blank, and cut by TrueType
/// glyphs or of a saved size.
fn has_knockout_rect(line: &TextLine<'_>) -> bool {
    let own_box = line.glyphs.is_some() || line.face.inverted_box.is_some();
    own_box && line.face.inverted && !line.content.trim().is_empty()
}

/// [`inverted_glyph_rect`] for a line placed at `at`, a board string's or a
/// footprint text's alike. A saved box the ink refuses is refused here
/// too, so a string that draws nothing has no pick box either.
pub(crate) fn knockout_rect(
    line: &TextLine<'_>,
    at: &TextPlacement,
) -> Result<Option<Shape>, GeomError> {
    if !has_knockout_rect(line) {
        return Ok(None);
    }
    if !line.face.has_usable_box() {
        return Err(GeomError::Unrepresentable("text.inverted_box"));
    }
    let Knockout { boxed, span_mm, .. } = inverted_knockout(line)?;
    let placed_at = TextPlacement {
        anchor: justified_centre(at, line.justify, span_mm)?,
        ..*at
    };
    let centre = placed_at.offset_mm(
        nm_to_mm(boxed.min.x) / 2.0 + nm_to_mm(boxed.max.x) / 2.0,
        nm_to_mm(boxed.min.y) / 2.0 + nm_to_mm(boxed.max.y) / 2.0,
    )?;
    Ok(Some(Shape::Rect {
        center: centre,
        half_w: boxed.width() / 2,
        half_h: boxed.height() / 2,
        rotation_deg: at.rotation_deg,
    }))
}

/// Why [`board_text_ink`] refuses `text` before any geometry is built: an
/// inverted margin out of bounds, a placement that cannot be represented,
/// or a string that may reach past the coordinate range. Cheap, so
/// `update` may ask it of every string; None for a blank string, which
/// draws nothing but is not refused. The ink asks it first, so a string it
/// passes fails later only on a fault in its glyph data.
pub fn board_text_refusal(text: &BoardText) -> Option<GeomError> {
    if text.text.trim().is_empty() {
        return None;
    }
    let at = match board_text_placement(text) {
        Ok(at) => at,
        Err(refused) => return Some(refused),
    };
    let line = TextLine {
        content: &text.text,
        face: &text.face,
        glyphs: text.glyphs(),
        size_mm: board_text_size_mm(text.font_size),
        justify: HAlign::Center,
    };
    text_refusal(&line, &at)
}

/// Why [`text_ink`] cannot draw `line` at `at`, from the cheap checks a
/// board string and a footprint text share: an inverted margin out of
/// bounds, or a line that may reach past the coordinate range. None for a
/// blank line.
pub fn text_refusal(line: &TextLine<'_>, at: &TextPlacement) -> Option<GeomError> {
    if line.content.trim().is_empty() {
        return None;
    }
    if line.face.inverted && !line.face.has_usable_margin() {
        return Some(GeomError::Unrepresentable("text.inverted_margin"));
    }
    if line.face.inverted && !line.face.has_usable_box() {
        return Some(GeomError::Unrepresentable("text.inverted_box"));
    }
    (!fits_the_range(line, at)).then_some(GeomError::Unrepresentable("text.extent"))
}

/// Whether every point `line` may ink at `at` is inside the coordinate
/// range: its anchor plus a reach no part of the line passes, at any
/// rotation or justification (the whole width, twice the size for the cap
/// height, pen and glyph overhang, and the inverted margin or saved box).
fn fits_the_range(line: &TextLine<'_>, at: &TextPlacement) -> bool {
    let size = line.size_mm;
    let width = (line.glyphs).map_or(0.0, |glyphs| glyphs.width_mm.abs());
    let width = width.max(stroke_text_width_mm(line.content, size));
    let reach = width + 2.0 * size + line.face.knockout_reach_mm(size);
    let limit = (MAX_ABS_NM / NM_PER_MM) as f64;
    let inside = |at: f64| at.is_finite() && at.abs() + reach <= limit;
    reach.is_finite() && inside(nm_to_mm(at.anchor.x)) && inside(nm_to_mm(at.anchor.y))
}

/// The glyph areas in the text's frame, nm.
fn glyph_areas(glyphs: &DrawnGlyphs) -> Result<Vec<Polygon>, GeomError> {
    let ring = |points: &[signex_types::pcb::Point]| -> Result<Vec<PointNm>, GeomError> {
        (points.iter())
            .map(|p| {
                Ok(PointNm::new(
                    mm_to_nm(p.x, "glyph.x")?,
                    mm_to_nm(p.y, "glyph.y")?,
                ))
            })
            .collect()
    };
    (glyphs.regions.iter())
        .map(|region| {
            let holes = region.holes.iter().map(|hole| ring(hole));
            Ok(Polygon::new(
                ring(&region.outline)?,
                holes.collect::<Result<_, _>>()?,
            ))
        })
        .collect()
}

/// The pen's strokes of stroke text `size_mm` high as areas in the text's
/// frame, nm, each stroke's round ends kept.
fn stroke_areas(content: &str, size_mm: f64) -> Result<Vec<Polygon>, GeomError> {
    let strokes = text_strokes(content, &OWN_FRAME, size_mm, HAlign::Center)?;
    let rings: Vec<Polygon> = (pen_strokes(strokes, size_mm)?.into_iter())
        .map(|shape| Polygon::new(shape.covering_ring(PEN_ARC_STEPS), Vec::new()))
        .collect();
    Ok(union(&rings, &[]))
}

/// The text's own frame: x along the line, y down, from the anchor.
const OWN_FRAME: TextPlacement = TextPlacement {
    anchor: PointNm::ORIGIN,
    rotation_deg: 0.0,
    mirrored: false,
};

/// The bounds of `areas`' outer rings; None for no areas.
fn ink_bounds(areas: &[Polygon]) -> Option<RectNm> {
    RectNm::bounding(areas.iter().flat_map(|area| area.outer.iter().copied()))
}

/// The box an inverted TrueType string's knockout grows from (#4541): the
/// bounds of its ink, widened along the line over leading spaces to the
/// pen's start and over trailing spaces to its end (the line runs from
/// `-width_mm / 2` to `width_mm / 2`). Its height is the ink's alone. With
/// no ink, the line's box.
fn glyph_reach(
    content: &str,
    ink: &[Polygon],
    width_mm: f64,
    size_mm: f64,
) -> Result<RectNm, GeomError> {
    let line = line_box(width_mm, size_mm)?;
    let Some(mut reach) = ink_bounds(ink) else {
        return Ok(line);
    };
    if content.starts_with(char::is_whitespace) {
        reach.min.x = reach.min.x.min(line.min.x);
    }
    if content.ends_with(char::is_whitespace) {
        reach.max.x = reach.max.x.max(line.max.x);
    }
    Ok(reach)
}

/// The line's box in the text's frame: its width centred on the anchor,
/// the cap height centred on it too.
fn line_box(width_mm: f64, size_mm: f64) -> Result<RectNm, GeomError> {
    let half_w = mm_to_nm(width_mm / 2.0, "text.width")?.abs();
    let half_h = mm_to_nm(size_mm / 2.0, "text.size")?.abs();
    Ok(RectNm::new(
        PointNm::new(-half_w, -half_h),
        PointNm::new(half_w, half_h),
    ))
}

/// `areas` in the text's frame placed at `at`: moved, turned and, on the
/// bottom side, mirrored; rewound as the region operations give them.
fn placed(areas: &[Polygon], at: &TextPlacement) -> Result<Vec<Polygon>, GeomError> {
    let place = |points: &[PointNm]| -> Result<Vec<PointNm>, GeomError> {
        (points.iter())
            .map(|p| at.offset_mm(nm_to_mm(p.x), nm_to_mm(p.y)))
            .collect()
    };
    let moved: Vec<Polygon> = (areas.iter())
        .map(|area| {
            let holes = area.holes.iter().map(|hole| place(hole));
            Ok(Polygon::new(
                place(&area.outer)?,
                holes.collect::<Result<_, _>>()?,
            ))
        })
        .collect::<Result<_, GeomError>>()?;
    Ok(union(&moved, &[]))
}

#[cfg(test)]
#[path = "inverted_box_tests.rs"]
mod inverted_box_tests;
#[cfg(test)]
#[path = "board_text_shape_tests.rs"]
mod tests;
