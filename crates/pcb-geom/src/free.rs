//! The shapes of a board's free primitives (#2373) and of its strings:
//! what the pick index, the copper list and the design rule check read.
//! A free pad goes through the footprint pad geometry in the board's own
//! frame (`signex_types::pcb_free::free_pad_frame`); an arc is its chords,
//! each a capsule of the arc's width; a dimension is its strokes and the
//! box of its value; a string is the box its glyphs fill.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{BoardText, Pad, PcbBoard};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_style::GLYPH_ADVANCE;
use signex_types::pcb_free::free_pad_frame;

use crate::end_cap::piece_shape;
use crate::shape::Shape;
use crate::transform::pad_shape;
use crate::units::{GeomError, PointNm, mm_to_nm};

/// How far an arc's chords may stray from the arc, mm: 5 µm, well under
/// any manufacturing tolerance.
pub const ARC_CHORD_ERROR_MM: f64 = 0.005;

/// A free pad's copper.
pub fn free_pad_shape(pad: &Pad) -> Result<Shape, GeomError> {
    pad_shape(&free_pad_frame(), pad)
}

/// Whether `arc` lies on a copper layer this build knows.
pub fn arc_is_copper(arc: &TrackArc) -> bool {
    parse_pcb_layer(&arc.layer).is_some_and(|l| l.is_copper())
}

/// An arc as capsules of its width along its chords
/// ([`ARC_CHORD_ERROR_MM`]); a negative width counts as its magnitude. An
/// arc that ends other than Round is its square-ended pieces, round dots
/// at the inner chord ends (#2575).
pub fn arc_shapes(arc: &TrackArc) -> Result<Vec<Shape>, GeomError> {
    let radius = (mm_to_nm(arc.width, "arc.width")? / 2).abs();
    if !arc.end_cap.is_round() {
        return arc
            .stroke_pieces(ARC_CHORD_ERROR_MM)
            .iter()
            .map(|piece| piece_shape(piece, radius, "arc"))
            .collect();
    }
    let points = arc
        .points(ARC_CHORD_ERROR_MM)
        .into_iter()
        .map(|p| PointNm::from_mm(p, "arc"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(points
        .windows(2)
        .map(|pair| Shape::Capsule {
            a: pair[0],
            b: pair[1],
            radius,
        })
        .collect())
}

/// A dimension as the capsules of its strokes and the box of each text it
/// draws (#2906: a baseline or datum has one per point, a centre mark
/// none). None for a dimension that draws nothing
/// (`BoardDimension::drawing`).
pub fn dimension_shapes(dimension: &BoardDimension) -> Result<Vec<Shape>, GeomError> {
    let Some(drawing) = dimension.drawing() else {
        return Ok(Vec::new());
    };
    let mut shapes = drawing
        .strokes
        .iter()
        .enumerate()
        .map(|(index, (a, b))| {
            let width = dimension.stroke_width(index);
            Ok(Shape::Capsule {
                a: PointNm::from_mm(*a, "dimension")?,
                b: PointNm::from_mm(*b, "dimension")?,
                radius: (mm_to_nm(width, "dimension.line_width")? / 2).abs(),
            })
        })
        .collect::<Result<Vec<_>, GeomError>>()?;
    for arrow in &drawing.filled_arrows {
        shapes.push(triangle(arrow)?);
    }
    for label in &drawing.labels {
        shapes.push(text_box(
            label.at,
            dimension.text_length(&label.text),
            dimension.text_height,
            label.rotation_deg,
        )?);
    }
    Ok(shapes)
}

/// A filled arrowhead as a counter-clockwise polygon.
fn triangle(corners: &[signex_types::pcb::Point; 3]) -> Result<Shape, GeomError> {
    let mut ring = corners
        .iter()
        .map(|p| PointNm::from_mm(*p, "dimension.arrow"))
        .collect::<Result<Vec<_>, _>>()?;
    let [a, b, c] = corners;
    if (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) < 0.0 {
        ring.reverse();
    }
    Ok(Shape::Polygon {
        ring: ring.into(),
        radius: 0,
    })
}

/// The box a board string's glyphs fill, centred on its position and
/// turned with it.
pub fn text_shape(text: &BoardText) -> Result<Shape, GeomError> {
    if !text.rotation.is_finite() {
        return Err(GeomError::Unrepresentable("text.rotation"));
    }
    // An inverted TrueType string is picked on its knockout's own box.
    if let Some(knockout) = crate::board_text_shape::inverted_glyph_rect(text)? {
        return Ok(knockout);
    }
    let height = signex_types::pcb_text_face::board_text_size_mm(text.font_size);
    let chars = text.text.chars().count().max(1) as f64;
    // A string in its TrueType face is as wide as its glyphs; an inverted
    // one fills its box, margin and all (#4383).
    let width = (text.glyphs()).map_or(height * GLYPH_ADVANCE * chars, |g| g.width_mm);
    let margin = if text.face.inverted {
        2.0 * text.face.inverted_margin_mm(height)
    } else {
        0.0
    };
    text_box(
        text.position,
        width + margin,
        height + margin,
        text.rotation,
    )
}

fn text_box(
    center: signex_types::pcb::Point,
    width: f64,
    height: f64,
    rotation_deg: f64,
) -> Result<Shape, GeomError> {
    Ok(Shape::Rect {
        center: PointNm::from_mm(center, "text.position")?,
        half_w: (mm_to_nm(width, "text width")? / 2).abs(),
        half_h: (mm_to_nm(height, "text height")? / 2).abs(),
        rotation_deg,
    })
}

/// The copper arcs and free pads on `net`, in board order. Empty for net 0.
pub fn free_copper_on(board: &PcbBoard, net: u32) -> impl Iterator<Item = crate::ItemRef> + '_ {
    let arcs = board
        .free
        .arcs
        .iter()
        .filter(move |a| net != 0 && a.net == net && arc_is_copper(a))
        .map(|a| crate::ItemRef::Arc(a.uuid));
    let pads = board
        .free
        .pads
        .iter()
        .filter(move |p| net != 0 && p.net.as_ref().is_some_and(|n| n.number == net))
        .map(|p| crate::ItemRef::FreePad(p.uuid));
    arcs.chain(pads)
}

#[cfg(test)]
#[path = "free_dimension_tests.rs"]
mod dimension_tests;
