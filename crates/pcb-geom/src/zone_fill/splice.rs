//! A fill's rings with some of their edges replaced (#4139): the last step
//! of a refill near a change (`nearby`). Anything the edges leave open or
//! undecided gives `None`, and the pour is filled in full.

use std::collections::{HashMap, HashSet};

use crate::rect::RectNm;
use crate::region::{Polygon, twice_signed_area};
use crate::shape_overlap::point_in_polygon;
use crate::units::PointNm;

/// One edge of a ring, in the ring's direction.
pub(super) type Edge = (PointNm, PointNm);

/// A ring's corners, in order.
type Ring = Vec<PointNm>;

/// `polygon`'s outer ring and its holes.
pub(super) fn rings(polygon: &Polygon) -> impl Iterator<Item = &[PointNm]> {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .map(Vec::as_slice)
}

/// The edges of `polygon`'s rings.
pub(super) fn edges(polygon: &Polygon) -> impl Iterator<Item = Edge> + '_ {
    rings(polygon).flat_map(ring_edges)
}

fn ring_edges(ring: &[PointNm]) -> impl Iterator<Item = Edge> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

/// `pieces` in one order whatever order they were made in: each ring from
/// its least corner, the holes and the pieces by their corners. A fill in
/// full and a refill then give equal lists.
pub(super) fn ordered(pieces: Vec<Polygon>) -> Vec<Polygon> {
    let mut pieces: Vec<Polygon> = (pieces.into_iter())
        .map(|piece| {
            let mut holes: Vec<Ring> = piece.holes.into_iter().map(from_least_corner).collect();
            holes.sort_unstable();
            Polygon::new(from_least_corner(piece.outer), holes)
        })
        .collect();
    pieces.sort_unstable_by(|a, b| (&a.outer, &a.holes).cmp(&(&b.outer, &b.holes)));
    pieces
}

fn from_least_corner(mut ring: Ring) -> Ring {
    // A ring that meets itself has a corner twice; the next one decides.
    let least = (0..ring.len()).min_by_key(|&i| (ring[i], ring[(i + 1) % ring.len()]));
    ring.rotate_left(least.unwrap_or(0));
    ring
}

/// `copper` without the edges `removed` and with the edges `added`, in the
/// order of [`ordered`]; `None` when that does not give closed rings, each
/// hole in a piece, or when rings meet at a corner that changed.
pub(super) fn spliced(
    copper: &[&Polygon],
    removed: &HashSet<Edge>,
    added: &HashSet<Edge>,
) -> Option<Vec<Polygon>> {
    let mut cutting = Cutting {
        removed,
        corners: added.iter().flat_map(|e| [e.0, e.1]).collect(),
        found: 0,
        open: OpenEdges::default(),
    };
    let mut kept: Vec<(Option<&Ring>, Vec<&Ring>)> = Vec::with_capacity(copper.len());
    for polygon in copper {
        let outer = cutting.keeps(&polygon.outer)?.then_some(&polygon.outer);
        let mut holes = Vec::with_capacity(polygon.holes.len());
        for hole in &polygon.holes {
            if cutting.keeps(hole)? {
                holes.push(hole);
            }
        }
        kept.push((outer, holes));
    }
    if cutting.found != removed.len() {
        return None;
    }
    cutting.open.add(added.iter().copied())?;
    let (outers, holes) =
        (cutting.open.closed()?.into_iter()).partition(|ring: &Ring| twice_signed_area(ring) > 0);
    joined(kept, outers, holes)
}

/// The rings of a fill, taken apart where edges go.
struct Cutting<'a> {
    removed: &'a HashSet<Edge>,
    /// The ends of the edges that come.
    corners: HashSet<PointNm>,
    /// How many of `removed` the rings had.
    found: usize,
    /// What is left of the rings that lost an edge.
    open: OpenEdges,
}

impl Cutting<'_> {
    /// Whether `ring` stays whole; `None` when it meets an edge that comes.
    fn keeps(&mut self, ring: &Ring) -> Option<bool> {
        let gone = (ring_edges(ring).filter(|e| self.removed.contains(e))).count();
        if gone == 0 {
            return (!ring.iter().any(|p| self.corners.contains(p))).then_some(true);
        }
        self.found += gone;
        let rest = ring_edges(ring).filter(|e| !self.removed.contains(e));
        self.open.add(rest)?;
        Some(false)
    }
}

/// The pieces of the rings `kept` (an outer ring that stayed, with the holes
/// that stayed) and of the new `outers` and `holes`.
fn joined(
    kept: Vec<(Option<&Ring>, Vec<&Ring>)>,
    outers: Vec<Ring>,
    holes: Vec<Ring>,
) -> Option<Vec<Polygon>> {
    // A hole stays with its piece unless that piece's outer ring went or a
    // new outer ring may lie round the hole.
    let new: Vec<RectNm> = outers.iter().filter_map(|ring| bounds(ring)).collect();
    let near_new = |ring: &Ring| bounds(ring).is_some_and(|b| new.iter().any(|n| n.intersects(&b)));
    let mut loose = holes;
    let mut pieces: Vec<Polygon> = Vec::with_capacity(kept.len() + outers.len());
    for (outer, holes) in kept {
        let holes = holes.into_iter().cloned();
        match outer {
            Some(outer) if !near_new(outer) => {
                pieces.push(Polygon::new(outer.clone(), holes.collect()));
            }
            Some(outer) => {
                loose.extend(holes);
                pieces.push(Polygon::new(outer.clone(), Vec::new()));
            }
            None => loose.extend(holes),
        }
    }
    pieces.extend((outers.into_iter()).map(|ring| Polygon::new(ring, Vec::new())));
    let boxes: Vec<Option<RectNm>> = pieces.iter().map(Polygon::bounds).collect();
    let owners = (loose.iter())
        .map(|hole| owner(&pieces, &boxes, hole))
        .collect::<Option<Vec<usize>>>()?;
    for (at, hole) in owners.into_iter().zip(loose) {
        pieces[at].holes.push(hole);
    }
    Some(ordered(pieces))
}

fn bounds(ring: &[PointNm]) -> Option<RectNm> {
    RectNm::bounding(ring.iter().copied())
}

/// The piece `hole` is cut from: the smallest whose outer ring holds it.
fn owner(pieces: &[Polygon], boxes: &[Option<RectNm>], hole: &[PointNm]) -> Option<usize> {
    let (&corner, within) = (hole.first()?, bounds(hole)?);
    (0..pieces.len())
        .filter(|&at| boxes[at].is_some_and(|b| b.contains_rect(&within)))
        .filter(|&at| point_in_polygon(&pieces[at].outer, corner))
        .min_by_key(|&at| twice_signed_area(&pieces[at].outer).abs())
}

/// Edges not yet joined to rings, by the corner each starts from.
#[derive(Default)]
struct OpenEdges {
    next: HashMap<PointNm, PointNm>,
}

impl OpenEdges {
    /// `None` when two edges start from one corner: which follows which is
    /// then not decided.
    fn add(&mut self, edges: impl IntoIterator<Item = Edge>) -> Option<()> {
        (edges.into_iter())
            .all(|(from, to)| self.next.insert(from, to).is_none())
            .then_some(())
    }

    /// The rings the edges close; `None` when one stays open.
    fn closed(mut self) -> Option<Vec<Ring>> {
        let mut rings = Vec::new();
        while let Some(&start) = self.next.keys().next() {
            let mut ring = vec![start];
            let mut at = self.next.remove(&start)?;
            while at != start {
                ring.push(at);
                at = self.next.remove(&at)?;
            }
            if ring.len() < 3 {
                return None;
            }
            rings.push(ring);
        }
        Some(rings)
    }
}

#[cfg(test)]
#[path = "splice_tests.rs"]
mod tests;
