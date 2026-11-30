//! The copper of a stroke that ends other than Round (#2575): a square-ended
//! piece is a turned [`Shape::Rect`], so the pick index, the copper list
//! and the design rule check measure the cap that is drawn and
//! manufactured. The pieces themselves come from
//! `signex_types::pcb_end_cap::stroke_pieces`.

use signex_types::pcb::BoardGraphic;
use signex_types::pcb_end_cap::{EndCap, StrokePiece};

use crate::graphic::{GraphicShape, PlacedGraphic};
use crate::shape::Shape;
use crate::units::{GeomError, PointNm};

/// The copper of `piece`, `radius` nm on each side of its line.
pub fn piece_shape(
    piece: &StrokePiece,
    radius: i64,
    field: &'static str,
) -> Result<Shape, GeomError> {
    let a = PointNm::from_mm(piece.a, field)?;
    let b = PointNm::from_mm(piece.b, field)?;
    Ok(if piece.is_round {
        Shape::Capsule { a, b, radius }
    } else {
        square_ended(a, b, radius, 0)
    })
}

/// The rectangle of a stroke from `a` to `b`, `radius` nm on each side of
/// its line, reaching `reach` nm past each end. A stroke with no length
/// stands upright.
pub fn square_ended(a: PointNm, b: PointNm, radius: i64, reach: i64) -> Shape {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = (dx as f64).hypot(dy as f64);
    Shape::Rect {
        center: PointNm::new(a.x + dx / 2, a.y + dy / 2),
        half_w: (length / 2.0).round() as i64 + reach,
        half_h: radius,
        rotation_deg: direction_deg(dx, dy),
    }
}

/// The angle of `(dx, dy)` in degrees, exact along the axes so an upright
/// track turns no corner by rounding.
fn direction_deg(dx: i64, dy: i64) -> f64 {
    match (dx.signum(), dy.signum()) {
        (0, 0) | (1, 0) => 0.0,
        (0, 1) => 90.0,
        (-1, 0) => 180.0,
        (0, -1) => 270.0,
        _ => (dy as f64).atan2(dx as f64).to_degrees(),
    }
}

/// The square-ended copper of a board line that ends other than Round;
/// `None` for a Round cap or a drawing that is not a line, whose strokes
/// stay as they are.
fn capped_line(graphic: &BoardGraphic, placed: &PlacedGraphic) -> Option<Shape> {
    let cap = graphic.drawn_end_cap();
    let GraphicShape::Line { a, b } = placed.shape else {
        return None;
    };
    if cap.is_round() {
        return None;
    }
    let radius = placed.width / 2;
    let reach = if cap == EndCap::Square { radius } else { 0 };
    Some(square_ended(a, b, radius, reach))
}

/// A board drawing's strokes with its line's cap: `strokes` (the drawing
/// as round-ended capsules) but a line that ends other than Round is its
/// rectangle.
pub fn board_graphic_strokes(
    graphic: &BoardGraphic,
    placed: &PlacedGraphic,
    strokes: Vec<Shape>,
) -> Vec<Shape> {
    match capped_line(graphic, placed) {
        Some(shape) => vec![shape],
        None => strokes,
    }
}

#[cfg(test)]
#[path = "end_cap_tests.rs"]
mod tests;
