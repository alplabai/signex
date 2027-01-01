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
use signex_types::pcb_text_face::{DrawnGlyphs, board_text_size_mm};
use signex_types::schematic::HAlign;

use crate::drawn_copper::pen_strokes;
use crate::graphic::board_text_placement;
use crate::rect::RectNm;
use crate::region::{Polygon, difference, union};
use crate::shape::Shape;
use crate::stroke_font::{stroke_text_width_mm, text_stroke_width_mm, text_strokes};
use crate::text::TextPlacement;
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
    if !text.face.inverted {
        return match text.glyphs() {
            Some(glyphs) => Ok(BoardTextInk::Filled(placed(&glyph_areas(glyphs)?, &at)?)),
            None => Ok(BoardTextInk::Strokes {
                strokes: text_strokes(&text.text, &at, size, HAlign::Center)?,
                pen_mm: text_stroke_width_mm(size),
            }),
        };
    }
    let (ink, boxed) = match text.glyphs() {
        Some(glyphs) => glyph_knockout(text, glyphs)?,
        None => {
            let ink = stroke_areas(&text.text, size)?;
            let width_mm = stroke_text_width_mm(&text.text, size) + text_stroke_width_mm(size);
            let line = line_box(width_mm, size)?;
            let reach = ink_bounds(&ink).map_or(line, |inked| line.union(&inked));
            let margin = text.face.inverted_margin_mm(size);
            (
                ink,
                reach.inflate(mm_to_nm(margin, "text.inverted_margin")?),
            )
        }
    };
    // With margin 0 a solid glyph fills its box, and the cut is empty: the
    // string then draws nothing, as the source's knockout does.
    let cut = difference(&[Polygon::new(boxed.corners().to_vec(), Vec::new())], &ink);
    Ok(BoardTextInk::Filled(placed(&cut, &at)?))
}

/// An inverted TrueType string's glyph areas and its knockout's box in the
/// text's frame (#4541): [`glyph_reach`] grown by the margin.
fn glyph_knockout(
    text: &BoardText,
    glyphs: &DrawnGlyphs,
) -> Result<(Vec<Polygon>, RectNm), GeomError> {
    let size = board_text_size_mm(text.font_size);
    let ink = glyph_areas(glyphs)?;
    let reach = glyph_reach(&text.text, &ink, glyphs.width_mm, size)?;
    let margin = text.face.inverted_margin_mm(size);
    Ok((
        ink,
        reach.inflate(mm_to_nm(margin, "text.inverted_margin")?),
    ))
}

/// The box an inverted TrueType string's knockout fills, as a turned
/// rectangle on the board: what the index keeps for it, so a pick lands
/// where the knockout is drawn (#4541). None for a blank string, one that
/// is not inverted, and one with no glyphs drawn.
pub(crate) fn inverted_glyph_rect(text: &BoardText) -> Result<Option<Shape>, GeomError> {
    let glyphs = match text.glyphs() {
        Some(glyphs) if text.face.inverted && !text.text.trim().is_empty() => glyphs,
        _ => return Ok(None),
    };
    let (_, boxed) = glyph_knockout(text, glyphs)?;
    let at = board_text_placement(text)?;
    let centre = at.offset_mm(
        nm_to_mm(boxed.min.x) / 2.0 + nm_to_mm(boxed.max.x) / 2.0,
        nm_to_mm(boxed.min.y) / 2.0 + nm_to_mm(boxed.max.y) / 2.0,
    )?;
    Ok(Some(Shape::Rect {
        center: centre,
        half_w: boxed.width() / 2,
        half_h: boxed.height() / 2,
        rotation_deg: text.rotation,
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
    if text.face.inverted && !text.face.has_usable_margin() {
        return Some(GeomError::Unrepresentable("text.inverted_margin"));
    }
    if let Err(refused) = board_text_placement(text) {
        return Some(refused);
    }
    (!fits_the_range(text)).then_some(GeomError::Unrepresentable("text.extent"))
}

/// Whether every point `text` may ink is inside the coordinate range: its
/// anchor plus a reach no part of the line passes, at any rotation (the
/// whole width, twice the size for the cap height, pen and glyph overhang,
/// and the inverted margin).
fn fits_the_range(text: &BoardText) -> bool {
    let size = board_text_size_mm(text.font_size);
    let width = (text.glyphs()).map_or(0.0, |glyphs| glyphs.width_mm.abs());
    let width = width.max(stroke_text_width_mm(&text.text, size));
    let margin = if text.face.inverted {
        text.face.inverted_margin_mm(size)
    } else {
        0.0
    };
    let reach = width + 2.0 * size + margin;
    let limit = (MAX_ABS_NM / NM_PER_MM) as f64;
    let inside = |at: f64| at.is_finite() && at.abs() + reach <= limit;
    reach.is_finite() && inside(text.position.x) && inside(text.position.y)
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
#[path = "board_text_shape_tests.rs"]
mod tests;
