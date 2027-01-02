//! Copper of no net (Caner, 2026-11-24, #2883): a board drawing on a copper
//! layer is copper along its stroke (a text frame's lines too), and a board
//! string on a copper layer is copper along the strokes of its glyphs, as is
//! a footprint's designator or comment on copper (#4383). The
//! design rule check, the pour fill and the router read this one list, so
//! they agree with the conductor image the Gerber writes.

use signex_types::pcb::{BoardGraphic, BoardText, Footprint, PcbBoard};
use signex_types::schematic::HAlign;

use crate::copper::{CopperItem, layer_mask};
use crate::end_cap::board_graphic_strokes;
use crate::graphic::{board_graphic_placement, is_polygon_token};
use crate::graphic_index::copper_graphic_strokes;
use crate::index::ItemRef;
use crate::pick_filter::PickKind;
use crate::region::Polygon;
use crate::shape::Shape;
use crate::stroke_font::{text_stroke_width_mm, text_strokes_within};
use crate::text::{BoardTextField, property_index, property_text_layer};
use crate::text_frame::{text_frame_lines, text_frame_size_mm};
use crate::units::{GeomError, PointNm, mm_to_nm};

/// Why a board drawing or string on copper gives no copper. The Gerber
/// skips and reports exactly these items, so it agrees with this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawnCopperFault {
    /// A `graphic_type` this build does not place.
    UnknownKind,
    /// A drawing missing the points its kind needs.
    MissingPoints,
    /// A coordinate, size or angle the geometry cannot hold.
    Geometry(GeomError),
}

impl From<GeomError> for DrawnCopperFault {
    fn from(error: GeomError) -> Self {
        DrawnCopperFault::Geometry(error)
    }
}

/// Every board drawing and string on a copper layer as copper of net 0,
/// one item per stroke piece, all pieces with the identity of their
/// drawing or string. A drawing or string that [`board_graphic_copper`] or
/// [`board_text_copper`] refuses gives no copper at all.
pub fn drawn_copper(board: &PcbBoard) -> Vec<CopperItem> {
    let mut out = Vec::new();
    for graphic in &board.graphics {
        let layers = layer_mask(std::iter::once(graphic.layer.as_str()));
        if layers == 0 {
            continue;
        }
        let Ok(shapes) = board_graphic_copper(graphic) else {
            continue;
        };
        // A polygon is no kind the Graphics tools draw: it picks as other.
        let kind = graphic.kind().map_or(PickKind::Other, PickKind::of_graphic);
        let item = ItemRef::Graphic {
            graphic: graphic.uuid,
            kind,
        };
        push(&mut out, item, layers, shapes);
    }
    for text in &board.texts {
        let layers = layer_mask(std::iter::once(text.layer.as_str()));
        if layers == 0 {
            continue;
        }
        if let Ok(shapes) = board_text_copper(text) {
            push(&mut out, ItemRef::Text(text.uuid), layers, shapes);
        }
    }
    for (item, layers, shapes) in footprint_texts_on_copper(board) {
        push(&mut out, item, layers, shapes);
    }
    out
}

/// Every footprint designator and comment on a copper layer that converts
/// to copper, as a board string on copper is (#4383): copper of no net,
/// one geometry for the Gerber and the design rule check.
pub(crate) fn footprint_texts_on_copper(
    board: &PcbBoard,
) -> impl Iterator<Item = (ItemRef, u32, Vec<Shape>)> + '_ {
    (board.footprints.iter()).flat_map(|footprint| footprint_text_copper_items(footprint, None))
}

/// The designators and comments of `footprint` on a copper layer, as
/// copper items (#4383). The layer is read before a text is laid out, so a
/// silkscreen text costs nothing; with `near`, a text that could not reach
/// it is not laid out either (#3498).
pub(crate) fn footprint_text_copper_items(
    footprint: &Footprint,
    near: Option<&crate::rect::RectNm>,
) -> Vec<(ItemRef, u32, Vec<Shape>)> {
    let mut out = Vec::new();
    for field in BoardTextField::ALL {
        let Some(index) = property_index(footprint, field) else {
            continue;
        };
        let property = &footprint.properties[index];
        if property.hidden || property.value.trim().is_empty() {
            continue;
        }
        let Some(copper) = property_text_layer(footprint, property).copper() else {
            continue;
        };
        if let Some(bounds) = near
            && !property_may_reach(footprint, property, bounds)
        {
            continue;
        }
        let Some(Ok(text)) = crate::text::footprint_text(footprint, field) else {
            continue;
        };
        if let Ok(shapes) = footprint_text_copper(&text) {
            let item = ItemRef::FootprintText {
                footprint: footprint.uuid,
                field,
            };
            out.push((item, 1 << crate::copper::layer_bit(copper), shapes));
        }
    }
    out
}

/// Whether a designator's or comment's ink could reach `bounds`, by the
/// same generous box a board string's is judged by.
fn property_may_reach(
    footprint: &Footprint,
    property: &signex_types::property::PcbProperty,
    bounds: &crate::rect::RectNm,
) -> bool {
    let Ok(placement) = crate::text::property_text_placement(footprint, property) else {
        return true;
    };
    crate::copper::ink_may_reach(
        placement.anchor,
        (
            &property.value,
            crate::text::property_text_size_mm(property),
        ),
        (property.glyphs(), &property.face),
        bounds,
    )
}

fn push(out: &mut Vec<CopperItem>, item: ItemRef, layers: u32, shapes: Vec<Shape>) {
    out.extend(shapes.into_iter().map(|shape| CopperItem {
        item,
        net: 0,
        layers,
        shape,
        pad_center: None,
    }));
}

/// A board drawing's copper, were it on a copper layer: its stroke and, for
/// a text frame, the strokes of its lines; for a `poly` or `polygon`, its
/// closed outline at its width, as the Gerber draws it. All or nothing: a
/// drawing any part of which does not convert is refused whole, with why
/// (a polygon of fewer than two points misses its points).
pub fn board_graphic_copper(graphic: &BoardGraphic) -> Result<Vec<Shape>, DrawnCopperFault> {
    if graphic.kind().is_none() && !is_polygon_token(&graphic.graphic_type) {
        return Err(DrawnCopperFault::UnknownKind);
    }
    let placed = board_graphic_placement(graphic)?.ok_or(DrawnCopperFault::MissingPoints)?;
    let mut shapes = board_graphic_strokes(graphic, &placed, copper_graphic_strokes(&placed));
    let size = text_frame_size_mm(graphic);
    for line in text_frame_lines(graphic)? {
        let strokes = text_strokes_within(
            &line.text,
            &line.placement,
            size,
            HAlign::Center,
            line.width_mm,
        )?;
        shapes.extend(pen_strokes(strokes, size)?);
    }
    Ok(shapes)
}

/// A board string's ink, were it on a copper layer, placed as the canvas
/// and the Gerber place it: its glyph strokes, or its filled TrueType or
/// inverted areas (#4383) cut into one-ring pieces.
pub fn board_text_copper(text: &BoardText) -> Result<Vec<Shape>, DrawnCopperFault> {
    let size = signex_types::pcb_text_face::board_text_size_mm(text.font_size);
    ink_copper(crate::board_text_shape::board_text_ink(text)?, size)
}

/// A footprint designator's or comment's ink, were it on a copper layer, as
/// [`board_text_copper`] gives a board string's (#4383).
pub fn footprint_text_copper(
    text: &crate::text::FootprintText,
) -> Result<Vec<Shape>, DrawnCopperFault> {
    ink_copper(text.ink()?, text.size_mm)
}

/// A text's ink as copper: its strokes with the pen of text `size_mm`
/// high, or its filled areas cut into one-ring pieces.
fn ink_copper(ink: crate::BoardTextInk, size_mm: f64) -> Result<Vec<Shape>, DrawnCopperFault> {
    match ink {
        crate::BoardTextInk::Strokes { strokes, .. } => {
            pen_strokes(strokes, size_mm).map_err(DrawnCopperFault::from)
        }
        crate::BoardTextInk::Filled(areas) => Ok(filled_pieces(&areas)),
    }
}

/// A board string's printed ink as the silkscreen check and its fix measure
/// it: the same ink [`board_text_copper`] gives, the pen's strokes of a
/// stroke string (#4409) or the filled pieces of a TrueType or inverted one
/// (#4383), so the check measures what the Gerber prints. A string that
/// draws nothing, blank or refused, is no silkscreen.
pub fn board_text_silk(text: &BoardText) -> Result<Vec<Shape>, DrawnCopperFault> {
    board_text_copper(text)
}

/// Filled ink cut into one-ring shapes.
fn filled_pieces(areas: &[Polygon]) -> Vec<Shape> {
    crate::region::hole_free_pieces(areas)
        .into_iter()
        .filter(|piece| piece.outer.len() >= 3)
        .map(|piece| Shape::Polygon {
            ring: crate::shape_polygon::ccw_ring(piece.outer),
            radius: 0,
        })
        .collect()
}

/// Polylines written with the pen of text `size_mm` high, as capsules: one
/// per piece, a lone point a dot.
pub(crate) fn pen_strokes(
    strokes: Vec<Vec<PointNm>>,
    size_mm: f64,
) -> Result<Vec<Shape>, GeomError> {
    let radius = (mm_to_nm(text_stroke_width_mm(size_mm), "text.pen")? / 2).abs();
    let mut shapes = Vec::new();
    for points in strokes {
        match points.as_slice() {
            [] => {}
            [dot] => shapes.push(Shape::Capsule {
                a: *dot,
                b: *dot,
                radius,
            }),
            _ => shapes.extend(points.windows(2).map(|pair| Shape::Capsule {
                a: pair[0],
                b: pair[1],
                radius,
            })),
        }
    }
    Ok(shapes)
}

#[cfg(test)]
#[path = "drawn_copper_tests.rs"]
mod tests;
