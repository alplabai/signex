//! The parts not on the board: a footprint whose body
//! ([`checked_body`]: the courtyard outline, else the box of its pads, else
//! its origin) reaches outside the board outline. One answer for the DRC
//! rule `builtin::part_outside_board` and `board_status`'s
//! `parts.off_board`, so the two always count the same parts.

use std::collections::HashSet;

use signex_types::pcb::{Footprint, PcbBoard};
use uuid::Uuid;

use crate::body::checked_body;
use crate::region::{Polygon, difference, twice_signed_area};
use crate::units::{GeomError, PointNm};

/// Points per quarter turn of a round body's ring.
const RING_STEPS: usize = 8;

/// A part whose body reaches outside the board outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffBoardPart {
    pub footprint: Uuid,
    /// How far the body reaches past the outline at its farthest point,
    /// nm, rounded up; 0 when no corner is outside and only an edge
    /// crosses a notch of the outline.
    pub overhang_nm: i64,
}

/// What the outline check found, in board order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OffBoard {
    pub parts: Vec<OffBoardPart>,
    /// The parts whose body did not convert, so where they are is unknown.
    pub unmeasured: Vec<(Uuid, GeomError)>,
    /// Why no part was checked: an outline point that did not convert.
    pub outline_error: Option<GeomError>,
}

/// The board outline as a polygon; `None` without three points, an error
/// for a point the geometry cannot hold: then nothing says where the board
/// is.
pub fn board_outline_polygon(board: &PcbBoard) -> Option<Result<Polygon, GeomError>> {
    if board.outline.len() < 3 {
        return None;
    }
    let ring = (board.outline.iter())
        .map(|p| PointNm::from_mm(*p, "outline"))
        .collect::<Result<Vec<_>, _>>();
    Some(ring.map(|ring| Polygon::new(ring, Vec::new())))
}

/// Every part of `board` whose body is not inside its outline; `None` when
/// the board has no outline ([`board_outline_polygon`]). An outline that
/// does not convert checks no part and says why in
/// [`OffBoard::outline_error`].
pub fn parts_off_board(board: &PcbBoard) -> Option<OffBoard> {
    let outline = match board_outline_polygon(board)? {
        Ok(outline) => outline,
        Err(error) => {
            return Some(OffBoard {
                outline_error: Some(error),
                ..OffBoard::default()
            });
        }
    };
    let mut found = OffBoard::default();
    for footprint in &board.footprints {
        match body_overhang(&outline, footprint) {
            Ok(None) => {}
            Ok(Some(overhang_nm)) => found.parts.push(OffBoardPart {
                footprint: footprint.uuid,
                overhang_nm,
            }),
            Err(error) => found.unmeasured.push((footprint.uuid, error)),
        }
    }
    Some(found)
}

/// The footprints [`parts_off_board`] finds, in board order, a part whose
/// body did not convert counted off the board too. `None` without an
/// outline, or with one that does not convert.
pub fn off_board_footprints(board: &PcbBoard) -> Option<Vec<Uuid>> {
    let found = parts_off_board(board).filter(|found| found.outline_error.is_none())?;
    let off: HashSet<Uuid> = (found.parts.iter().map(|p| p.footprint))
        .chain(found.unmeasured.iter().map(|(id, _)| *id))
        .collect();
    let ids = (board.footprints.iter())
        .filter(|fp| off.contains(&fp.uuid))
        .map(|fp| fp.uuid)
        .collect();
    Some(ids)
}

/// How far `footprint`'s body reaches past `outline`: `None` when all of
/// it is inside (on the edge counts as inside), else the overhang of
/// [`OffBoardPart::overhang_nm`]. An error when the body does not convert.
pub fn body_overhang(outline: &Polygon, footprint: &Footprint) -> Result<Option<i64>, GeomError> {
    let ring = checked_body(footprint)?.ring(RING_STEPS);
    let reach = (ring.iter())
        .filter(|p| !outline.contains_point(**p))
        .map(|p| distance_to_ring(&outline.outer, *p))
        .max();
    if reach.is_some() {
        return Ok(reach);
    }
    // Every corner inside. A body is convex, so inside a convex outline it is
    // inside whole; only a notch of a concave outline can cut an edge, and
    // only then is the overlay run.
    if is_convex(&outline.outer) || twice_signed_area(&ring) == 0 {
        return Ok(None);
    }
    let crosses = difference(
        &[Polygon::new(ring, Vec::new())],
        std::slice::from_ref(outline),
    )
    .iter()
    .any(|piece| piece.twice_area() > 0);
    Ok(crosses.then_some(0))
}

/// Whether the closed `ring` turns one way only, straight corners allowed.
fn is_convex(ring: &[PointNm]) -> bool {
    let n = ring.len();
    let mut sign = 0;
    for i in 0..n {
        let (a, b, c) = (ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        let turn = i128::from(b.x - a.x) * i128::from(c.y - b.y)
            - i128::from(b.y - a.y) * i128::from(c.x - b.x);
        match (sign, turn.signum()) {
            (_, 0) => {}
            (0, s) => sign = s,
            (s, t) if s != t => return false,
            _ => {}
        }
    }
    true
}

/// The distance from `p` to the nearest edge of the closed `ring`, whole nm
/// rounded up so a point a hair outside never reads as on the edge.
pub fn distance_to_ring(ring: &[PointNm], p: PointNm) -> i64 {
    (0..ring.len())
        .map(|i| segment_distance(ring[i], ring[(i + 1) % ring.len()], p))
        .fold(f64::INFINITY, f64::min)
        .ceil() as i64
}

fn segment_distance(a: PointNm, b: PointNm, p: PointNm) -> f64 {
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let (px, py) = ((p.x - a.x) as f64, (p.y - a.y) as f64);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        ((px * dx + py * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt()
}

#[cfg(test)]
#[path = "off_board_tests.rs"]
mod tests;
