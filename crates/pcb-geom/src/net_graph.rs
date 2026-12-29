//! The copper of a few nets as a graph of touching items, for loop removal
//! (#3498): which pad, track, arc and via touches which, layer by layer.
//!
//! A pad or via touches by the copper it has on the shared layer
//! ([`pad_pieces`] / [`via_pieces`]), not its largest size: stricter than
//! the ratsnest's join, never looser. An arc is one node, all its chords
//! together. A netted zone is no node of the graph: an item meeting a
//! zone's outline is marked ([`NetGraph::on_zone`]), and zones join copper
//! only through their fill in [`NetGraph::keeps_islands`], as the ratsnest
//! joins it. A net with any item that does not become a node (a shape the
//! geometry cannot hold, a track on a layer that is not copper, a zone
//! outline that does not close) gives no graph. The neighbours come from an
//! R-tree of the items' boxes, so the build is near linear in the items.

use std::collections::{BTreeMap, BTreeSet};

use rstar::{AABB, RTree, RTreeObject};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_stack::StackLayerKind;

use crate::area_touch::{areas_meet, shape_meets_area};
use crate::copper::{
    layer_bit, layer_mask, no_net_copper_near, pad_pieces, pad_pieces_full, via_layers, via_pieces,
    via_pieces_full,
};
use crate::free::arc_shapes;
use crate::index::{ItemRef, track_shape};
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::{Shape, closest_on_segment, segment_distance_bounds, segments_intersect};
use crate::union_find::UnionFind;
use crate::units::PointNm;
use crate::zone_fill::{EdgeGaps, zone_area, zone_fills_of_nets_keeping_edges};

/// What kind of copper a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Pad,
    Track,
    Arc,
    Via,
}

/// One copper item of a net: its pieces of copper, each with the
/// [`layer_bit`] mask of the layers it is on.
#[derive(Debug, Clone)]
pub struct NetNode {
    pub item: ItemRef,
    pub kind: NodeKind,
    pub net: u32,
    pub locked: bool,
    /// A via that reaches a layer the stack pours as a plane.
    pub on_plane: bool,
    pieces: Vec<(u32, Shape)>,
    bounds: RectNm,
}

/// A netted zone: its layers, the copper its outline holds and its place on
/// the board.
struct NetZone {
    index: usize,
    net: u32,
    layers: u32,
    /// The outline less its holes as the design rule check reads it
    /// (`region::drawn_or_normalised`, #4266): a crossing outline is all it
    /// encloses, one with no area holds nothing.
    copper: Vec<Polygon>,
}

/// The copper of some nets and which items touch.
pub struct NetGraph {
    pub nodes: Vec<NetNode>,
    /// The nodes each node touches, by index.
    pub neighbours: Vec<BTreeSet<usize>>,
    /// The node meets the outline of a zone of its net.
    pub on_zone: Vec<bool>,
    /// How many candidate pairs the build tested: near linear in the
    /// nodes, never all pairs.
    pub pair_tests: usize,
    zones: Vec<NetZone>,
    nets: BTreeSet<u32>,
    by_item: BTreeMap<ItemRef, usize>,
}

/// What [`NetGraph::keeps_islands`] found, and how many pours it filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IslandCheck {
    pub kept: bool,
    pub pours_filled: usize,
}

/// Which copper a via or pad node holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rings {
    /// The copper it has: only the barrel where Remove Unused Pad Shapes
    /// took the ring off. An item left with no copper is no node.
    Kept,
    /// Every ring, removed or not: whether a removed ring is used (#3499).
    All,
}

/// The pads and vias of `net` on `board`, not in `route`, that the items
/// of `route` on that net touch (#3498): what loop removal reads before it
/// builds the whole graph. Empty when an item it reads cannot be read.
pub fn end_contacts(board: &PcbBoard, net: u32, route: &BTreeSet<ItemRef>) -> Vec<ItemRef> {
    let nets = BTreeSet::from([net]);
    let wanted = |kind: NodeKind, item: ItemRef| {
        route.contains(&item) || matches!(kind, NodeKind::Pad | NodeKind::Via)
    };
    let Some(nodes) = net_nodes(board, &nets, Rings::Kept, wanted) else {
        return Vec::new();
    };
    let (own, ends): (Vec<&NetNode>, Vec<&NetNode>) =
        nodes.iter().partition(|n| route.contains(&n.item));
    let mut found: Vec<ItemRef> = ends
        .iter()
        .filter(|end| own.iter().any(|r| nodes_touch(r, end)))
        .map(|end| end.item)
        .collect();
    found.sort();
    found
}

/// Whether every item of `nets` on both boards is in the same island on
/// each, both ways: none comes loose and no two islands join (#3498, gloss
/// while routing). Each board's pours join through their own fill,
/// recomputed. An item on one board only (a track merged away) is not
/// compared. A pour piece left touching no item fails too, piece by piece
/// ([`left_alone`]). `false` when either board's copper of `nets` cannot
/// all be read.
pub fn islands_match(before: &PcbBoard, after: &PcbBoard, nets: &BTreeSet<u32>) -> bool {
    islands_match_keeping_edges(before, after, nets, &EdgeGaps::none())
}

/// [`islands_match`] with each board's pours filled keeping the board
/// outline clearance `gaps` gives them (#4382), as the board shows them:
/// copper the edge gap takes away joins nothing on either board.
pub fn islands_match_keeping_edges(
    before: &PcbBoard,
    after: &PcbBoard,
    nets: &BTreeSet<u32>,
    gaps: &EdgeGaps,
) -> bool {
    let (Some(old), Some(new)) = (net_graph(before, nets), net_graph(after, nets)) else {
        return false;
    };
    let (was, was_pieces) = old.item_islands(before, gaps);
    let (now, now_pieces) = new.item_islands(after, gaps);
    if left_alone(&was_pieces, &now_pieces) {
        return false;
    }
    let mut forward: BTreeMap<usize, usize> = BTreeMap::new();
    let mut back: BTreeMap<usize, usize> = BTreeMap::new();
    for (item, &a) in &was {
        let Some(&b) = now.get(item) else {
            continue;
        };
        if *forward.entry(a).or_insert(b) != b || *back.entry(b).or_insert(a) != a {
            return false;
        }
    }
    true
}

/// One piece of zone copper of a graph's nets, as [`islands_match`] reads
/// it: its net, layers and area, and whether its island holds no item.
struct ZonePiece {
    net: u32,
    layers: u32,
    area: Polygon,
    alone: bool,
}

/// Whether a piece of zone copper touching no item `now` is copper that
/// was held `was`: it overlaps a piece of its net and layer that an item
/// held, or overlaps no piece at all (new floating copper). Piece by
/// piece, so a piece left alone is not hidden by another, of this net or
/// any other, that an item now reaches.
fn left_alone(was: &[ZonePiece], now: &[ZonePiece]) -> bool {
    now.iter().filter(|piece| piece.alone).any(|piece| {
        let under: Vec<&ZonePiece> = (was.iter())
            .filter(|old| old.net == piece.net && old.layers & piece.layers != 0)
            .filter(|old| areas_meet(&old.area, &piece.area))
            .collect();
        under.is_empty() || under.iter().any(|old| !old.alone)
    })
}

/// The graph of `nets`' copper on `board`; `None` when any pad, track,
/// arc, via or zone of those nets does not become a node.
pub fn net_graph(board: &PcbBoard, nets: &BTreeSet<u32>) -> Option<NetGraph> {
    graph(board, nets, Rings::Kept)
}

/// [`net_graph`] with every via and pad ring, removed or not, and no zone
/// of no net (#3499): what [`NetGraph::contact_layers`] reads to tell a
/// used ring from an unused one.
pub fn net_graph_all_rings(board: &PcbBoard, nets: &BTreeSet<u32>) -> Option<NetGraph> {
    graph(board, nets, Rings::All)
}

fn graph(board: &PcbBoard, nets: &BTreeSet<u32>, rings: Rings) -> Option<NetGraph> {
    let nodes = net_nodes(board, nets, rings, |_, _| true)?;
    let mut zones = Vec::new();
    for (index, zone) in board.zones.iter().enumerate() {
        let no_net = rings == Rings::All && zone.net == 0;
        if !nets.contains(&zone.net) || no_net {
            continue;
        }
        let layers = layer_mask(std::iter::once(zone.layer.as_str()));
        let outline = zone_area(zone).filter(|a| layers != 0 && a.outer.len() >= 3)?;
        zones.push(NetZone {
            index,
            net: zone.net,
            layers,
            copper: crate::region::drawn_or_normalised(outline),
        });
    }
    Some(NetGraph::new(nodes, zones, nets.clone()))
}

/// The nodes of `nets` on `board` that `wanted` takes; `None` when one of
/// them does not convert.
fn net_nodes(
    board: &PcbBoard,
    nets: &BTreeSet<u32>,
    rings: Rings,
    wanted: impl Fn(NodeKind, ItemRef) -> bool,
) -> Option<Vec<NetNode>> {
    let planes = plane_mask(board);
    let mut nodes = Vec::new();
    for footprint in &board.footprints {
        for pad in footprint
            .pads
            .iter()
            .filter(|p| nets.contains(&p.net_number()))
        {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            if wanted(NodeKind::Pad, item) {
                nodes.extend(pad_node(footprint, pad, item, rings)?);
            }
        }
    }
    let frame = free_pad_frame();
    for pad in board
        .free
        .pads
        .iter()
        .filter(|p| nets.contains(&p.net_number()))
    {
        let item = ItemRef::FreePad(pad.uuid);
        if wanted(NodeKind::Pad, item) {
            nodes.extend(pad_node(&frame, pad, item, rings)?);
        }
    }
    for segment in board.segments.iter().filter(|s| nets.contains(&s.net)) {
        let item = ItemRef::Track(segment.uuid);
        if !wanted(NodeKind::Track, item) {
            continue;
        }
        let layers = layer_mask(std::iter::once(segment.layer.as_str()));
        let shape = track_shape(segment).ok().filter(|_| layers != 0)?;
        let kind = (NodeKind::Track, segment.net, segment.locked);
        nodes.push(node(item, kind, vec![(layers, shape)])?);
    }
    for arc in board.free.arcs.iter().filter(|a| nets.contains(&a.net)) {
        let item = ItemRef::Arc(arc.uuid);
        if !wanted(NodeKind::Arc, item) {
            continue;
        }
        let layers = layer_mask(std::iter::once(arc.layer.as_str()));
        let shapes = arc_shapes(arc)
            .ok()
            .filter(|s| layers != 0 && !s.is_empty())?;
        let pieces = shapes.into_iter().map(|shape| (layers, shape)).collect();
        nodes.push(node(item, (NodeKind::Arc, arc.net, arc.locked), pieces)?);
    }
    for via in board.vias.iter().filter(|v| nets.contains(&v.net)) {
        let item = ItemRef::Via(via.uuid);
        if !wanted(NodeKind::Via, item) {
            continue;
        }
        let pieces = match rings {
            Rings::Kept => via_pieces(via),
            Rings::All => via_pieces_full(via),
        };
        let pieces = pieces.ok().filter(|_| via_layers(via) != 0)?;
        if pieces.is_empty() {
            continue;
        }
        let mut via_node = node(item, (NodeKind::Via, via.net, via.locked), pieces)?;
        via_node.on_plane = via_layers(via) & planes != 0;
        nodes.push(via_node);
    }
    Some(nodes)
}

/// The pad's node: `None` when its copper cannot be read, `Some(None)` when
/// every ring it had was removed.
fn pad_node(
    footprint: &Footprint,
    pad: &Pad,
    item: ItemRef,
    rings: Rings,
) -> Option<Option<NetNode>> {
    let pieces = match rings {
        Rings::Kept => pad_pieces(footprint, pad),
        Rings::All => pad_pieces_full(footprint, pad),
    };
    let pieces = pieces.ok()?;
    if pieces.is_empty() {
        return Some(None);
    }
    node(item, (NodeKind::Pad, pad.net_number(), false), pieces).map(Some)
}

fn node(
    item: ItemRef,
    (kind, net, locked): (NodeKind, u32, bool),
    pieces: Vec<(u32, Shape)>,
) -> Option<NetNode> {
    let bounds = pieces
        .iter()
        .map(|(_, shape)| shape.aabb())
        .reduce(|a, b| a.union(&b))?;
    Some(NetNode {
        item,
        kind,
        net,
        locked,
        on_plane: false,
        pieces,
        bounds,
    })
}

/// The [`layer_bit`] mask of the copper layers the board's stack pours as
/// planes, from the stack rows and the layer list's types.
fn plane_mask(board: &PcbBoard) -> u32 {
    let mut mask = 0;
    if let Some(stack) = &board.stackup {
        for row in stack.copper().filter(|r| r.kind == StackLayerKind::Plane) {
            if let Some(layer) = parse_pcb_layer(&row.layer).and_then(|l| l.copper()) {
                mask |= 1 << layer_bit(layer);
            }
        }
    }
    for def in &board.layers {
        let plane = ["plane", "power"]
            .iter()
            .any(|kind| def.layer_type.eq_ignore_ascii_case(kind));
        if plane {
            mask |= layer_mask(std::iter::once(def.name.as_str()));
        }
    }
    mask
}

/// Whether two nodes of one net share copper on a layer both are on.
pub fn nodes_touch(a: &NetNode, b: &NetNode) -> bool {
    a.net == b.net
        && a.bounds.intersects(&b.bounds)
        && a.pieces.iter().any(|(la, sa)| {
            b.pieces
                .iter()
                .any(|(lb, sb)| la & lb != 0 && sa.overlaps(sb))
        })
}

fn meets_area(node: &NetNode, net: u32, layers: u32, area: &Polygon) -> bool {
    node.net == net
        && area.bounds().is_some_and(|b| b.intersects(&node.bounds))
        && node
            .pieces
            .iter()
            .any(|(l, shape)| l & layers != 0 && shape_meets_area(shape, area))
}

/// The least angle, in degrees, at which two tracks that meet on an end pad
/// or via must part from it for that meeting to count as on the end
/// (#3498, review 2026-12-04). Below it two tracks leaving a 1 mm pad run
/// side by side for millimetres outside it: a route beside the old track,
/// which keeps the old run, as a crossing does.
pub const MIN_END_ANGLE_DEG: f64 = 30.0;

/// Whether two pieces part from `centre` (the end's middle) at
/// [`MIN_END_ANGLE_DEG`] or more. A disc has no direction and always parts.
fn part_widely(a: &Shape, b: &Shape, centre: PointNm) -> bool {
    let (Some(u), Some(v)) = (away_from(a, centre), away_from(b, centre)) else {
        return true;
    };
    let length = u.0.hypot(u.1) * v.0.hypot(v.1);
    let cos = (u.0 * v.0 + u.1 * v.1) / length;
    cos <= MIN_END_ANGLE_DEG.to_radians().cos()
}

/// A capsule's direction from its end nearer `centre` to its other end;
/// `None` for a disc or a capsule of no length.
fn away_from(shape: &Shape, centre: PointNm) -> Option<(f64, f64)> {
    let Shape::Capsule { a, b, .. } = *shape else {
        return None;
    };
    let (near, far) = if a.distance_sq(centre) <= b.distance_sq(centre) {
        (a, b)
    } else {
        (b, a)
    };
    let d = ((far.x - near.x) as f64, (far.y - near.y) as f64);
    (d != (0.0, 0.0)).then_some(d)
}

/// A disc's or capsule's centre line and radius (a disc's line is a
/// point); `None` for any other shape.
fn centre_line(shape: &Shape) -> Option<(PointNm, PointNm, i64)> {
    match *shape {
        Shape::Disc { center, radius } => Some((center, center, radius)),
        Shape::Capsule { a, b, radius } => Some((a, b, radius)),
        _ => None,
    }
}

/// Where two touching discs or capsules meet: the point their centre lines
/// cross, and, for each end of one centre line within reach of the other,
/// the midpoint between that end and the nearest point of the other line.
/// Straight lines that do not cross come nearest at an end, so these are
/// every place they meet. `None` when either is another shape.
fn contact_points(a: &Shape, b: &Shape) -> Option<Vec<PointNm>> {
    let (p, q, ra) = centre_line(a)?;
    let (r, s, rb) = centre_line(b)?;
    let reach = i128::from(ra.max(0)) + i128::from(rb.max(0));
    let mut points = Vec::new();
    for (end, (x, y)) in [(p, (r, s)), (q, (r, s)), (r, (p, q)), (s, (p, q))] {
        if segment_distance_bounds(x, y, end).ceil <= reach * reach {
            let foot = closest_on_segment(x, y, end);
            points.push(PointNm::new(
                end.x + (foot.x - end.x) / 2,
                end.y + (foot.y - end.y) / 2,
            ));
        }
    }
    if segments_intersect(p, q, r, s) {
        points.extend(crossing(p, q, r, s));
    }
    Some(points)
}

/// The point where the lines `p`–`q` and `r`–`s` cross; `None` when they
/// are parallel (then the ends give the contact points).
fn crossing(p: PointNm, q: PointNm, r: PointNm, s: PointNm) -> Option<PointNm> {
    let (dx, dy) = ((q.x - p.x) as f64, (q.y - p.y) as f64);
    let (ex, ey) = ((s.x - r.x) as f64, (s.y - r.y) as f64);
    let denom = dx * ey - dy * ex;
    if denom == 0.0 {
        return None;
    }
    let t = (((r.x - p.x) as f64) * ey - ((r.y - p.y) as f64) * ex) / denom;
    Some(PointNm::new(
        p.x + (t * dx).round() as i64,
        p.y + (t * dy).round() as i64,
    ))
}

/// A node's box in the R-tree, a nanometre wider every way so boxes that
/// only touch are found.
struct NodeBox {
    index: usize,
    envelope: AABB<[i128; 2]>,
}

impl NodeBox {
    fn new(index: usize, bounds: &RectNm) -> Self {
        let lo = |v: i64| i128::from(v) - 1;
        let hi = |v: i64| i128::from(v) + 1;
        NodeBox {
            index,
            envelope: AABB::from_corners(
                [lo(bounds.min.x), lo(bounds.min.y)],
                [hi(bounds.max.x), hi(bounds.max.y)],
            ),
        }
    }
}

impl RTreeObject for NodeBox {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

impl NetGraph {
    fn new(nodes: Vec<NetNode>, zones: Vec<NetZone>, nets: BTreeSet<u32>) -> Self {
        let boxes: Vec<NodeBox> = (nodes.iter().enumerate())
            .map(|(i, n)| NodeBox::new(i, &n.bounds))
            .collect();
        let envelopes: Vec<AABB<[i128; 2]>> = boxes.iter().map(|b| b.envelope).collect();
        let tree = RTree::bulk_load(boxes);
        let mut neighbours = vec![BTreeSet::new(); nodes.len()];
        let mut pair_tests = 0;
        for (i, envelope) in envelopes.iter().enumerate() {
            for other in tree.locate_in_envelope_intersecting(envelope) {
                let j = other.index;
                if j <= i {
                    continue;
                }
                pair_tests += 1;
                if nodes_touch(&nodes[i], &nodes[j]) {
                    neighbours[i].insert(j);
                    neighbours[j].insert(i);
                }
            }
        }
        let on_zone = (nodes.iter())
            .map(|n| {
                (zones.iter())
                    .any(|z| (z.copper.iter()).any(|area| meets_area(n, z.net, z.layers, area)))
            })
            .collect();
        let by_item = (nodes.iter().enumerate())
            .map(|(i, n)| (n.item, i))
            .collect();
        NetGraph {
            nodes,
            neighbours,
            on_zone,
            pair_tests,
            zones,
            nets,
            by_item,
        }
    }

    /// The node of `item`, when it is copper of the graph's nets.
    pub fn index_of(&self, item: ItemRef) -> Option<usize> {
        self.by_item.get(&item).copied()
    }

    /// Whether any of the nodes `set` overlaps copper of no net or copper
    /// drawn on `board` on a layer it is on; only that copper near the
    /// nodes is laid out.
    pub fn touches_foreign(&self, board: &PcbBoard, set: &BTreeSet<usize>) -> bool {
        let Some(bounds) = (set.iter())
            .map(|&i| self.nodes[i].bounds)
            .reduce(|a, b| a.union(&b))
        else {
            return false;
        };
        let foreign = no_net_copper_near(board, &bounds);
        set.iter().any(|&i| {
            let node = &self.nodes[i];
            foreign.iter().any(|f| {
                f.shape.aabb().intersects(&node.bounds)
                    && (node.pieces.iter())
                        .any(|(l, shape)| l & f.layers != 0 && shape.overlaps(&f.shape))
            })
        })
    }

    /// Whether every place where nodes `a` and `b` touch lies in the copper
    /// node `end` has on that layer: `a` and `b` meet on `end`, not beside
    /// it. Each touching pair of pieces is judged at its contact points
    /// ([`contact_points`]); a piece that is no disc or capsule is never
    /// judged inside. Two tracks must also part from the end at
    /// [`MIN_END_ANGLE_DEG`] or more: at a shallow angle they run side by
    /// side well past the end's copper while each contact point is in it.
    pub fn touch_within(&self, a: usize, b: usize, end: usize) -> bool {
        let (a, b, end) = (&self.nodes[a], &self.nodes[b], &self.nodes[end]);
        let centre = PointNm::new(
            end.bounds.min.x + (end.bounds.max.x - end.bounds.min.x) / 2,
            end.bounds.min.y + (end.bounds.max.y - end.bounds.min.y) / 2,
        );
        let mut met = false;
        for (la, sa) in &a.pieces {
            for (lb, sb) in &b.pieces {
                let shared = la & lb;
                if shared == 0 || !sa.overlaps(sb) {
                    continue;
                }
                let Some(points) = contact_points(sa, sb).filter(|p| !p.is_empty()) else {
                    return false;
                };
                met = true;
                let in_end = |at: PointNm| {
                    (end.pieces.iter()).any(|(le, se)| le & shared != 0 && se.contains(at, 0))
                };
                if !points.into_iter().all(in_end) || !part_widely(sa, sb, centre) {
                    return false;
                }
            }
        }
        met
    }

    /// Whether taking the nodes `removed` off `board` (the board the graph
    /// was built from) leaves every other item of the nets in the island it
    /// was in. First by the items' own contacts alone, which join no more
    /// than the copper does; only when that finds a split are the zones
    /// added, joining copper through their fill (the ratsnest's rule: a
    /// pour with no fill joins nothing), and only the pours of the graph's
    /// nets (and those filled before them) are filled.
    pub fn keeps_islands(&self, board: &PcbBoard, removed: &BTreeSet<usize>) -> IslandCheck {
        self.keeps_islands_keeping_edges(board, removed, &EdgeGaps::none())
    }

    /// [`Self::keeps_islands`] with each pour filled keeping the board
    /// outline clearance `gaps` gives it (#4382): pour copper the edge gap
    /// takes away joins nothing, as on the board.
    pub fn keeps_islands_keeping_edges(
        &self,
        board: &PcbBoard,
        removed: &BTreeSet<usize>,
        gaps: &EdgeGaps,
    ) -> IslandCheck {
        if self.same_islands(&[], removed) {
            return IslandCheck {
                kept: true,
                pours_filled: 0,
            };
        }
        let (areas, pours_filled) = self.zone_copper(board, gaps);
        IslandCheck {
            kept: self.same_islands(&areas, removed),
            pours_filled,
        }
    }

    /// The copper of the graph's zones on `board`: a pour's fill pieces (the
    /// pours of the graph's nets and those filled before them are filled),
    /// any other zone's outline; and how many pours were filled.
    fn zone_copper(&self, board: &PcbBoard, gaps: &EdgeGaps) -> (Vec<(u32, u32, Polygon)>, usize) {
        let fills = zone_fills_of_nets_keeping_edges(board, &self.nets, gaps);
        let pours_filled = fills.iter().count() + fills.unfilled_pours().len();
        let mut areas: Vec<(u32, u32, Polygon)> = Vec::new();
        for zone in &self.zones {
            if board.zones[zone.index].is_pour() {
                let pieces = fills.of(zone.index).map(|f| f.pieces.as_slice());
                for piece in pieces.unwrap_or_default() {
                    areas.push((zone.net, zone.layers, piece.clone()));
                }
            } else {
                let pieces = zone.copper.iter().cloned();
                areas.extend(pieces.map(|piece| (zone.net, zone.layers, piece)));
            }
        }
        (areas, pours_filled)
    }

    /// The island of every item of the graph on `board` (the board it was
    /// built from), the zones joining through their copper; and every piece
    /// of zone copper, marked when its island holds no item.
    fn item_islands(
        &self,
        board: &PcbBoard,
        gaps: &EdgeGaps,
    ) -> (BTreeMap<ItemRef, usize>, Vec<ZonePiece>) {
        let (areas, _) = self.zone_copper(board, gaps);
        let links = self.area_links(&areas);
        let roots = self.islands(areas.len(), &links, &BTreeSet::new());
        let count = self.nodes.len();
        let held: BTreeSet<usize> = roots[..count].iter().copied().collect();
        let pieces = (areas.into_iter().enumerate())
            .map(|(z, (net, layers, area))| ZonePiece {
                net,
                layers,
                area,
                alone: !held.contains(&roots[count + z]),
            })
            .collect();
        let items = (self.nodes.iter().enumerate())
            .map(|(i, node)| (node.item, roots[i]))
            .collect();
        (items, pieces)
    }

    /// Whether every node not in `removed`, and every area, is in the same
    /// island with and without `removed`.
    fn same_islands(&self, areas: &[(u32, u32, Polygon)], removed: &BTreeSet<usize>) -> bool {
        let links = self.area_links(areas);
        let with = self.islands(areas.len(), &links, &BTreeSet::new());
        let without = self.islands(areas.len(), &links, removed);
        let kept = (0..self.nodes.len() + areas.len()).filter(|i| !removed.contains(i));
        let mut forward: BTreeMap<usize, usize> = BTreeMap::new();
        let mut back: BTreeMap<usize, usize> = BTreeMap::new();
        for i in kept {
            let (a, b) = (with[i], without[i]);
            if *forward.entry(a).or_insert(b) != b || *back.entry(b).or_insert(a) != a {
                return false;
            }
        }
        true
    }

    /// Which node each area meets, and which areas meet each other, as
    /// pairs of island slots (areas after the nodes).
    fn area_links(&self, areas: &[(u32, u32, Polygon)]) -> Vec<(usize, usize)> {
        let count = self.nodes.len();
        let mut links = Vec::new();
        for (z, (net, layers, area)) in areas.iter().enumerate() {
            for (i, node) in self.nodes.iter().enumerate() {
                if meets_area(node, *net, *layers, area) {
                    links.push((count + z, i));
                }
            }
            for (w, (other_net, other_layers, other)) in areas.iter().enumerate().skip(z + 1) {
                if net == other_net && layers & other_layers != 0 && areas_meet(area, other) {
                    links.push((count + z, count + w));
                }
            }
        }
        links
    }

    /// The island root of every node, then of each of `areas` areas, with
    /// the `removed` nodes taken off.
    fn islands(
        &self,
        areas: usize,
        links: &[(usize, usize)],
        removed: &BTreeSet<usize>,
    ) -> Vec<usize> {
        let count = self.nodes.len();
        let mut sets = UnionFind::new(count + areas);
        for (i, near) in self.neighbours.iter().enumerate() {
            for &j in near.iter().filter(|&&j| j > i) {
                if !removed.contains(&i) && !removed.contains(&j) {
                    sets.union(i, j);
                }
            }
        }
        for &(a, b) in links {
            if !removed.contains(&a) && !removed.contains(&b) {
                sets.union(a, b);
            }
        }
        (0..count + areas).map(|i| sets.find(i)).collect()
    }
}

#[path = "net_graph_rings.rs"]
mod ring_contacts;

#[cfg(test)]
#[path = "net_graph_tests.rs"]
mod tests;
