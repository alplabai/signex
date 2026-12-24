//! A pour's copper after an edit, made again only near what changed
//! (#4139). The copper near the change is cut twice, from what cut it
//! before and from what cuts it now, both times from the same small part of
//! the board. An edge far from the change is the same both times, so what
//! differs is the edges the change replaced, and those are replaced in the
//! earlier fill (`splice`). `None` leaves the pour to a fill in full.

use std::collections::{HashMap, HashSet};

use signex_types::pcb::Zone;

use super::relief::Reliefs;
use super::splice::{Edge, edges, ordered, rings, spliced};
use super::{Cut, thinnest};
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::segments_intersect;
use crate::units::PointNm;

/// Room for the rounding of an offset or a crossing, nm.
const SLACK: i64 = 10_000;

/// The copper `after` leaves of the pour `zone`, from `copper`, which
/// `before` left of it.
pub(super) fn copper_after(
    zone: &Zone,
    copper: &[&Polygon],
    before: &Cut,
    after: &Cut,
    inside: Option<&[Polygon]>,
) -> Option<Vec<Polygon>> {
    // A hatch is drawn over the whole pour.
    if zone.pour_hatch().is_some() || before.area != after.area {
        return None;
    }
    let changed: Vec<RectNm> = (before.lists().into_iter().zip(after.lists()))
        .flat_map(|(was, is)| differing(was, is))
        .collect();
    if changed.is_empty() {
        return Some(ordered(copper.iter().map(|&piece| piece.clone()).collect()));
    }
    // Copper narrower than `thinnest` goes, so a change is felt that far.
    let reach = 2 * thinnest(zone) + SLACK;
    if on_slanted_border(&changed, after, inside, reach) {
        return None;
    }
    let near = around(&changed, after, inside, reach);
    let (was, is) = (before.part_in(&near), after.part_in(&near));
    if 2 * is.corners() > after.corners() {
        return None;
    }
    let (was, is) = (
        was.copper(zone, inside).ok()?,
        is.copper(zone, inside).ok()?,
    );
    let (removed, added) = replaced(&was, &is)?;
    spliced(copper, &removed, &added)
}

/// The bounds of each ring of one list and not of the other. A point beyond
/// them all lies in the same polygons of both lists.
fn differing(was: &[Polygon], is: &[Polygon]) -> Vec<RectNm> {
    let mut counts: HashMap<&[PointNm], i32> = HashMap::with_capacity(was.len());
    for (list, one) in [(was, 1), (is, -1)] {
        for ring in list.iter().flat_map(rings) {
            *counts.entry(ring).or_default() += one;
        }
    }
    (counts.into_iter())
        .filter(|&(_, count)| count != 0)
        .filter_map(|(ring, _)| RectNm::bounding(ring.iter().copied()))
        .collect()
}

/// Whether a border of the pour or the board that is neither horizontal nor
/// vertical passes within `reach` of what `changed`. Each cut in such a
/// border rounds to whole nm and turns the rest of it a little, so a cut
/// here depends on cuts far away: made again near the change alone, a
/// corner on it can come out 1 nm off the fill in full.
fn on_slanted_border(
    changed: &[RectNm],
    after: &Cut,
    inside: Option<&[Polygon]>,
    reach: i64,
) -> bool {
    let at: Vec<RectNm> = changed.iter().map(|b| b.inflate(reach)).collect();
    (after.area.iter().chain(inside.unwrap_or_default()))
        .flat_map(edges)
        .filter(|(a, b)| a.x != b.x && a.y != b.y)
        .any(|edge| at.iter().any(|rect| passes(edge, rect)))
}

/// Whether `edge` meets `rect`: it ends in it or crosses a diagonal of it.
fn passes((a, b): Edge, rect: &RectNm) -> bool {
    let (low, high) = (rect.min, rect.max);
    let (left, right) = (PointNm::new(low.x, high.y), PointNm::new(high.x, low.y));
    rect.contains_point(a)
        || rect.contains_point(b)
        || segments_intersect(a, b, low, high)
        || segments_intersect(a, b, left, right)
}

/// Where copper must be cut again for the change: round each edge that
/// passes within `reach` of what `changed`, over the edge's whole length,
/// so that whatever else crosses the edge is there too.
fn around(changed: &[RectNm], after: &Cut, inside: Option<&[Polygon]>, reach: i64) -> Vec<RectNm> {
    let at: Vec<RectNm> = changed.iter().map(|b| b.inflate(reach)).collect();
    let touched = |bounds: &RectNm| at.iter().any(|a| a.intersects(bounds));
    let all = (after.lists().into_iter().flatten())
        .chain(&after.area)
        .chain(inside.unwrap_or_default());
    let mut near: Vec<RectNm> = all
        .filter(|p| p.bounds().is_some_and(|b| touched(&b)))
        .flat_map(edges)
        .map(|(a, b)| RectNm::new(a, b))
        .filter(touched)
        .map(|edge| edge.inflate(reach))
        .collect();
    near.extend(at);
    near
}

/// The edges of `was` and not of `is`, and those of `is` and not of `was`;
/// `None` when an edge is there twice.
fn replaced(was: &[Polygon], is: &[Polygon]) -> Option<(HashSet<Edge>, HashSet<Edge>)> {
    let set = |pieces: &[Polygon]| {
        let mut set = HashSet::new();
        (pieces.iter().flat_map(edges))
            .all(|edge| set.insert(edge))
            .then_some(set)
    };
    let (was, is) = (set(was)?, set(is)?);
    Some((&was - &is, &is - &was))
}

impl Cut {
    /// What cuts the area, as lists that are compared one by one.
    fn lists(&self) -> [&[Polygon]; 3] {
        [&self.obstacles, &self.reliefs.clear, &self.reliefs.spokes]
    }

    fn corners(&self) -> usize {
        (self.lists().into_iter().flatten())
            .map(|p| edges(p).count())
            .sum()
    }

    /// The same area cut only by what comes into `near`. A hole beyond it is
    /// left closed.
    fn part_in(&self, near: &[RectNm]) -> Cut {
        let is_near = |ring: &[PointNm]| {
            RectNm::bounding(ring.iter().copied())
                .is_some_and(|b| near.iter().any(|n| n.intersects(&b)))
        };
        let part = |list: &[Polygon]| {
            (list.iter())
                .filter(|p| is_near(&p.outer))
                .map(|p| {
                    let holes = p.holes.iter().filter(|hole| is_near(hole));
                    Polygon::new(p.outer.clone(), holes.cloned().collect())
                })
                .collect()
        };
        Cut {
            area: self.area.clone(),
            obstacles: part(&self.obstacles),
            reliefs: Reliefs {
                clear: part(&self.reliefs.clear),
                spokes: part(&self.reliefs.spokes),
            },
        }
    }
}

#[cfg(test)]
#[path = "nearby_tests.rs"]
mod tests;
