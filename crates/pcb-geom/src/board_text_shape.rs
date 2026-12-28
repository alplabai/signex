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
use crate::stroke_font::{stroke_text_width_mm, text_stroke_width_mm, text_strokes};
use crate::text::TextPlacement;
use crate::units::{GeomError, PointNm, mm_to_nm, nm_to_mm};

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
            BoardTextInk::Filled(areas) => {
                RectNm::bounding(areas.iter().flat_map(|area| area.outer.iter().copied()))
            }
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
    let (ink, width_mm) = match text.glyphs() {
        Some(glyphs) => (glyph_areas(glyphs)?, glyphs.width_mm),
        None => (
            stroke_areas(&text.text, size)?,
            stroke_text_width_mm(&text.text, size) + text_stroke_width_mm(size),
        ),
    };
    let margin = text.face.inverted_margin_mm(size);
    let line = line_box(width_mm, size)?;
    let reach = RectNm::bounding(ink.iter().flat_map(|area| area.outer.iter().copied()))
        .map_or(line, |inked| line.union(&inked));
    let boxed = reach.inflate(mm_to_nm(margin, "text.inverted_margin")?);
    let cut = difference(&[Polygon::new(boxed.corners().to_vec(), Vec::new())], &ink);
    Ok(BoardTextInk::Filled(placed(&cut, &at)?))
}

/// Why [`board_text_ink`] refuses `text` before any geometry is built: an
/// inverted margin out of bounds, or a placement that cannot be
/// represented. Cheap, so `update` may ask it of every string; None for a
/// blank string, which draws nothing but is not refused.
pub fn board_text_refusal(text: &BoardText) -> Option<GeomError> {
    if text.text.trim().is_empty() {
        return None;
    }
    if text.face.inverted && !text.face.has_usable_margin() {
        return Some(GeomError::Unrepresentable("text.inverted_margin"));
    }
    board_text_placement(text).err()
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
