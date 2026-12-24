//! The ratsnest: the shortest unrouted connections that would join a
//! net's pads (#2192).
//!
//! Copper that already touches (a track across a pad, a via on a track,
//! two tracks crossing, anything on a same-net zone's copper, zones
//! overlapping each other) forms an island. A pour's copper is its fill,
//! with its holes and the clearance from other nets cut out (#2216).
//! Per net, the islands that hold pads are joined by a
//! minimum spanning forest. The answer is a pure function of the board and
//! is the same on every run: integer nm throughout, sorted output.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

use rstar::{AABB, PointDistance, RTree, RTreeObject};
use signex_types::pcb::PcbBoard;

use crate::area_touch::HoledArea;
use crate::copper::{CopperItem, collect_copper, layer_mask};
use crate::index::{BoardIndex, IndexedItem, ItemRef};
use crate::mst::{Edge, euclidean_mst, spanning_forest};
use crate::region::Polygon;
use crate::union_find::UnionFind;
use crate::units::PointNm;
use crate::workers::{OneWorker, Workers, results_on};
use crate::zone_fill::{ZoneFills, zone_area, zone_fills};

/// Up to this many pad pairs across a net's islands, they are joined at
/// their closest pads. Beyond it each island is reduced to one
/// representative pad. Counted in pairs, not pads: a big mostly-routed net
/// with a stray pad is few pairs and stays exact.
const EXACT_PAIR_LIMIT: usize = 1 << 22;

/// How many pairs of copper one job measures: few, as one pair with a big
/// pour costs as much as many with a small one.
const PAIRS_PER_JOB: usize = 32;

/// How many copper items one job looks round: each has few neighbours.
const NODES_PER_JOB: usize = 256;

/// One unrouted connection of net `net`, `from <= to` in `(x, y)` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RatLine {
    pub net: u32,
    pub from: PointNm,
    pub to: PointNm,
}

/// The ratsnest of `board`, sorted by `(net, from, to)`. Items whose
/// geometry does not convert are left out (see [`BoardIndex::rejected`]);
/// net 0 is no net. Computes the board's pour fills; a caller that holds
/// them already passes them to [`ratsnest_with_fills`].
pub fn ratsnest(board: &PcbBoard) -> Vec<RatLine> {
    ratsnest_with_fills(board, &zone_fills(board))
}

/// [`ratsnest`] with the pours' copper taken from `fills`, which must be
/// [`zone_fills`] of this same board.
pub fn ratsnest_with_fills(board: &PcbBoard, fills: &ZoneFills) -> Vec<RatLine> {
    let nodes = collect_copper(board);
    ratsnest_with_copper(board, fills, &nodes, &BoardIndex::build(board), &OneWorker)
}

/// [`ratsnest_with_fills`] over the board's netted copper `nodes`
/// ([`collect_copper`]) and its copper `index` ([`BoardIndex::build`]),
/// for a caller that holds them already, as the design rule check does.
pub fn ratsnest_with_copper(
    board: &PcbBoard,
    fills: &ZoneFills,
    nodes: &[CopperItem],
    index: &BoardIndex,
    workers: &dyn Workers,
) -> Vec<RatLine> {
    let Some(mut islands) = copper_islands_with(board, fills, nodes, index, workers) else {
        return Vec::new();
    };
    // Per net: island root -> the pad centres of that island.
    let mut nets: BTreeMap<u32, BTreeMap<usize, Vec<PointNm>>> = BTreeMap::new();
    for (i, node) in nodes.iter().enumerate() {
        if let Some(center) = node.pad_center {
            let root = islands.find(i);
            nets.entry(node.net)
                .or_default()
                .entry(root)
                .or_default()
                .push(center);
        }
    }
    let mut lines = Vec::new();
    for (net, by_root) in nets {
        let groups: Vec<Vec<PointNm>> = by_root.into_values().collect();
        for (a, b) in join_islands(&groups) {
            lines.push(RatLine {
                net,
                from: a.min(b),
                to: a.max(b),
            });
        }
    }
    lines.sort_unstable();
    lines
}

/// The board's copper items and which of them touch: one union-find set per
/// island (the zone pieces are sets after the items). `None` for a board
/// with no copper.
pub(crate) fn copper_islands(
    board: &PcbBoard,
    fills: &ZoneFills,
) -> Option<(Vec<CopperItem>, UnionFind)> {
    let nodes = collect_copper(board);
    let index = BoardIndex::build(board);
    let islands = copper_islands_with(board, fills, &nodes, &index, &OneWorker)?;
    Some((nodes, islands))
}

/// [`copper_islands`] of the copper `nodes` with the board's copper
/// `index`: the union-find sets alone, the nodes being the caller's.
fn copper_islands_with(
    board: &PcbBoard,
    fills: &ZoneFills,
    nodes: &[CopperItem],
    index: &BoardIndex,
    workers: &dyn Workers,
) -> Option<UnionFind> {
    if nodes.is_empty() {
        return None;
    }
    // Every node of an identity: an arc's chords share one (#2373).
    let mut slots: HashMap<ItemRef, Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        slots.entry(n.item).or_default().push(i);
    }
    let zones = collect_zones(board, fills);
    let mut islands = UnionFind::new(nodes.len() + zones.len());
    // The parts of one item are one copper: an arc's chords, and a pad's or
    // via's pieces, joined through its barrel (#3499).
    for parts in slots.values() {
        for pair in parts.windows(2) {
            islands.union(pair[0], pair[1]);
        }
    }
    // Each pair is looked at once, from its earlier node (#4139).
    let later_on = |i: usize| {
        let node = &nodes[i];
        (index.bounds_meeting(&node.shape.aabb()))
            .flat_map(|hit| copies(&slots, nodes, hit))
            .filter(|&j| j > i)
            .filter(|&j| nodes[j].net == node.net && nodes[j].layers & node.layers != 0)
            .filter(|&j| node.shape.overlaps(&nodes[j].shape))
            .map(|j| (i, j))
            .collect::<Vec<_>>()
    };
    let met = results_on(workers, nodes.len().div_ceil(NODES_PER_JOB), |at| {
        let from = at * NODES_PER_JOB;
        (from..nodes.len().min(from + NODES_PER_JOB))
            .flat_map(later_on)
            .collect::<Vec<_>>()
    });
    for (i, j) in met.into_iter().flatten() {
        islands.union(i, j);
    }
    // A zone's copper joins every same-net item it overlaps on a shared
    // layer; the zone pieces are nodes after the items and hold no pad.
    let mut near = Vec::new();
    for (z, zone) in zones.iter().enumerate() {
        let Some(bounds) = zone.area.bounds() else {
            continue;
        };
        for hit in index.bounds_meeting(&bounds) {
            near.extend(
                copies(&slots, nodes, hit)
                    .filter(|&j| nodes[j].net == zone.net && nodes[j].layers & zone.layers != 0)
                    .map(|j| (z, j)),
            );
        }
    }
    let areas: Vec<HoledArea> = zones.iter().map(|z| HoledArea::new(&z.area)).collect();
    let on_zone = |z: usize, j: usize| areas[z].meets_shape(&nodes[j].shape);
    for (z, j) in pairs_that_meet(workers, &near, on_zone) {
        islands.union(nodes.len() + z, j);
    }
    // Same-net zone copper on a shared layer that meets is one copper.
    let tree = RTree::bulk_load(
        zones
            .iter()
            .enumerate()
            .filter_map(|(z, zone)| ZoneBox::new(z, zone))
            .collect(),
    );
    let mut near = Vec::new();
    for entry in tree.iter() {
        let zone = &zones[entry.zone];
        for other in tree.locate_in_envelope_intersecting(&entry.envelope) {
            let peer = &zones[other.zone];
            if other.zone > entry.zone && peer.net == zone.net && peer.layers & zone.layers != 0 {
                near.push((entry.zone, other.zone));
            }
        }
    }
    let zones_meet = |a: usize, b: usize| areas[a].meets(&areas[b]);
    for (a, b) in pairs_that_meet(workers, &near, zones_meet) {
        islands.union(nodes.len() + a, nodes.len() + b);
    }
    Some(islands)
}

/// The pairs of `near` that `meets` takes, in their order in `near`, looked
/// at in groups on `workers`: the measuring is the slow part of the islands,
/// joining them is not (#4138).
fn pairs_that_meet(
    workers: &dyn Workers,
    near: &[(usize, usize)],
    meets: impl Fn(usize, usize) -> bool + Sync,
) -> Vec<(usize, usize)> {
    let groups: Vec<&[(usize, usize)]> = near.chunks(PAIRS_PER_JOB).collect();
    let met = results_on(workers, groups.len(), |at| {
        (groups[at].iter().copied())
            .filter(|&(a, b)| meets(a, b))
            .collect::<Vec<_>>()
    });
    met.into_iter().flatten().collect()
}

/// The nodes the index entry `hit` stands for: every copy of its item, or
/// of an item held as several parts (an arc's chords) the part it is, the
/// parts being joined already.
fn copies<'a>(
    slots: &'a HashMap<ItemRef, Vec<usize>>,
    nodes: &'a [CopperItem],
    hit: &'a IndexedItem,
) -> impl Iterator<Item = usize> + 'a {
    let parts = hit.item.is_multi_part();
    slots
        .get(&hit.item)
        .into_iter()
        .flatten()
        .copied()
        .filter(move |&j| !parts || nodes[j].shape == hit.shape)
}

/// The pad-to-pad links that join `groups` (one list of pad centres per
/// island) into a single tree.
fn join_islands(groups: &[Vec<PointNm>]) -> Vec<(PointNm, PointNm)> {
    if groups.len() < 2 {
        return Vec::new();
    }
    if cross_island_pairs(groups) > EXACT_PAIR_LIMIT {
        let reps: Vec<PointNm> = groups.iter().map(|g| representative(g)).collect();
        return euclidean_mst(&reps)
            .into_iter()
            .map(|e| (reps[e.a], reps[e.b]))
            .collect();
    }
    if groups.len() > 24 || cross_island_pairs(groups) > 1024 {
        return join_islands_rtree(groups);
    }
    let mut edges = Vec::new();
    let mut ends: HashMap<(usize, usize), (PointNm, PointNm)> = HashMap::new();
    for i in 0..groups.len() {
        for j in i + 1..groups.len() {
            let best = groups[i]
                .iter()
                .flat_map(|&a| groups[j].iter().map(move |&b| (a.distance_sq(b), a, b)))
                .min();
            if let Some((weight, a, b)) = best {
                edges.push(Edge { a: i, b: j, weight });
                ends.insert((i, j), (a, b));
            }
        }
    }
    spanning_forest(groups.len(), &edges)
        .into_iter()
        .filter_map(|e| ends.get(&(e.a, e.b)).copied())
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PadNode {
    point: PointNm,
    island: usize,
    id: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CandidateEdge {
    dist_sq: i128,
    lo: PointNm,
    hi: PointNm,
    from_pad_id: usize,
    to_island: usize,
    a: PointNm,
    b: PointNm,
}

impl RTreeObject for PadNode {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_point([i128::from(self.point.x), i128::from(self.point.y)])
    }
}

impl PointDistance for PadNode {
    fn distance_2(&self, point: &[i128; 2]) -> i128 {
        let dx = i128::from(self.point.x) - point[0];
        let dy = i128::from(self.point.y) - point[1];
        dx * dx + dy * dy
    }
}

fn nearest_unvisited_pad(rtree: &RTree<PadNode>, p: PointNm) -> Option<(i128, PadNode)> {
    let query = [i128::from(p.x), i128::from(p.y)];
    let first = rtree.nearest_neighbor(&query)?;
    let best_d = first.distance_2(&query);
    let mut best = *first;
    for cand in rtree.locate_within_distance(query, best_d) {
        if (cand.point, cand.island, cand.id) < (best.point, best.island, best.id) {
            best = *cand;
        }
    }
    Some((best_d, best))
}

/// Exact multi-island MST via lazy-heap Prim backed by an `rstar::RTree` of
/// unvisited pads, avoiding O(P²) pairwise enumeration and edge sorting.
fn join_islands_rtree(groups: &[Vec<PointNm>]) -> Vec<(PointNm, PointNm)> {
    let Some(start_island) = groups.iter().position(|g| !g.is_empty()) else {
        return Vec::new();
    };
    let non_empty_islands = groups.iter().filter(|g| !g.is_empty()).count();
    if non_empty_islands < 2 {
        return Vec::new();
    }

    let total_pads: usize = groups.iter().map(Vec::len).sum();
    let mut all_pads = Vec::with_capacity(total_pads);
    let mut island_ranges = vec![0..0; groups.len()];
    let mut rtree_nodes = Vec::with_capacity(total_pads.saturating_sub(groups[start_island].len()));
    for (island, group) in groups.iter().enumerate() {
        let start = all_pads.len();
        for &point in group {
            let node = PadNode {
                point,
                island,
                id: all_pads.len(),
            };
            all_pads.push(node);
            if island != start_island {
                rtree_nodes.push(node);
            }
        }
        island_ranges[island] = start..all_pads.len();
    }

    let mut rtree = RTree::bulk_load(rtree_nodes);
    let mut in_tree = vec![false; groups.len()];
    in_tree[start_island] = true;

    let mut heap: BinaryHeap<Reverse<CandidateEdge>> = BinaryHeap::with_capacity(total_pads);
    let push_nearest = |rtree: &RTree<PadNode>,
                        from_pad: PadNode,
                        heap: &mut BinaryHeap<Reverse<CandidateEdge>>| {
        if let Some((dist_sq, to_pad)) = nearest_unvisited_pad(rtree, from_pad.point) {
            let a = from_pad.point;
            let b = to_pad.point;
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            heap.push(Reverse(CandidateEdge {
                dist_sq,
                lo,
                hi,
                from_pad_id: from_pad.id,
                to_island: to_pad.island,
                a,
                b,
            }));
        }
    };

    for pad_id in island_ranges[start_island].clone() {
        push_nearest(&rtree, all_pads[pad_id], &mut heap);
    }

    let mut out = Vec::with_capacity(non_empty_islands - 1);
    while out.len() < non_empty_islands - 1 {
        let Some(Reverse(edge)) = heap.pop() else {
            break;
        };
        if in_tree[edge.to_island] {
            push_nearest(&rtree, all_pads[edge.from_pad_id], &mut heap);
            continue;
        }
        in_tree[edge.to_island] = true;
        out.push((edge.a, edge.b));
        if out.len() == non_empty_islands - 1 {
            break;
        }
        for pad_id in island_ranges[edge.to_island].clone() {
            rtree.remove(&all_pads[pad_id]);
        }
        push_nearest(&rtree, all_pads[edge.from_pad_id], &mut heap);
        for pad_id in island_ranges[edge.to_island].clone() {
            push_nearest(&rtree, all_pads[pad_id], &mut heap);
        }
    }
    out
}

/// How many pad pairs lie in different islands: `(P^2 - sum n_i^2) / 2`.
fn cross_island_pairs(groups: &[Vec<PointNm>]) -> usize {
    let pads: usize = groups.iter().map(Vec::len).sum();
    let same: usize = groups.iter().map(|g| g.len() * g.len()).sum();
    pads.saturating_mul(pads).saturating_sub(same) / 2
}

/// The pad nearest the island's centroid, ties to the lower `(x, y)`.
fn representative(pads: &[PointNm]) -> PointNm {
    let n = pads.len() as i128;
    let sum_x: i128 = pads.iter().map(|p| i128::from(p.x)).sum();
    let sum_y: i128 = pads.iter().map(|p| i128::from(p.y)).sum();
    // Compare n*p with the sums, so no division rounds.
    let off = |p: &PointNm| {
        let dx = i128::from(p.x) * n - sum_x;
        let dy = i128::from(p.y) * n - sum_y;
        dx * dx + dy * dy
    };
    pads.iter()
        .copied()
        .min_by_key(|p| (off(p), *p))
        .unwrap_or(PointNm::ORIGIN)
}

/// A zone's bounding box in the R-tree that pairs overlapping zones.
struct ZoneBox {
    zone: usize,
    envelope: AABB<[i128; 2]>,
}

impl ZoneBox {
    fn new(zone: usize, copper: &ZoneCopper) -> Option<Self> {
        let r = copper.area.bounds()?;
        Some(ZoneBox {
            zone,
            envelope: AABB::from_corners(
                [i128::from(r.min.x), i128::from(r.min.y)],
                [i128::from(r.max.x), i128::from(r.max.y)],
            ),
        })
    }
}

impl RTreeObject for ZoneBox {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

/// A zone's copper on its one layer: for a pour, one piece of its fill
/// (holes and the clearance from other nets cut out); for any other zone,
/// its outline less its usable holes.
struct ZoneCopper {
    net: u32,
    layers: u32,
    area: Polygon,
}

fn collect_zones(board: &PcbBoard, fills: &ZoneFills) -> Vec<ZoneCopper> {
    let mut out = Vec::new();
    for (index, zone) in board.zones.iter().enumerate() {
        let layers = layer_mask(std::iter::once(zone.layer.as_str()));
        if zone.net == 0 || layers == 0 {
            continue;
        }
        if zone.is_pour() {
            let pieces = fills
                .of(index)
                .map(|f| f.pieces.as_slice())
                .unwrap_or_default();
            out.extend(pieces.iter().map(|area| ZoneCopper {
                net: zone.net,
                layers,
                area: area.clone(),
            }));
        } else if let Some(area) = zone_area(zone).filter(|a| !a.outer.is_empty()) {
            out.push(ZoneCopper {
                net: zone.net,
                layers,
                area,
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "ratsnest_tests.rs"]
mod tests;
