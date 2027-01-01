//! Glossing (#2408): the selected routes made shorter and smoother by
//! cutting their corners. Where exactly two selected tracks of one net,
//! layer, width and attributes meet at a free corner (no other track or arc
//! end, pad, free pad, via or pinned point there), the two become one
//! straight track between their far ends, when that track keeps the
//! clearance to copper of other nets and stays out of keepouts that forbid
//! routing, and still touches every copper of its net that touched either
//! track (a branch ending mid-track, a via, a pad, an area). Repeated until
//! no corner can go. The ends of a route never move, so nothing it connects
//! comes loose. Rules: `docs/PCB_TOOLS.md`, "Gloss".
//!
//! [`GlossRules`] narrows it for gloss while routing (#3498): the corner
//! rule a joined track must keep and no turn sharper than 90° at its ends
//! (Weak), and, strict, no new contact of its net, the board edge and
//! through cutouts kept clear, an unplated hole with no copper layer seen
//! on every layer.

use std::collections::{BTreeMap, BTreeSet};

use signex_types::corner::CornerMode;
use signex_types::pcb::{Footprint, Pad, PcbBoard, Point, Segment};
use signex_types::pcb_free::free_pad_frame;
use uuid::Uuid;

use crate::bare_hole::is_bare_hole;
use crate::copper::{layer_mask, pad_layers, via_layers};
use crate::drill_slot::pad_hole_shape;
use crate::index::{ItemRef, track_shape, via_shape};
use crate::obstacle::{
    Copper, KeepoutArea, NewCopper, Obstacle, clashes, copper_obstacles, keepout_areas,
};
use crate::shape::Shape;
use crate::transform::{pad_shape, pad_world_center};
use crate::units::{PointNm, mm_to_nm};

/// What [`gloss`] changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Glossed {
    /// Tracks kept with new end points, as they are now.
    pub replaced: Vec<Segment>,
    /// Tracks merged into a neighbour.
    pub removed: Vec<Uuid>,
}

impl Glossed {
    pub fn is_empty(&self) -> bool {
        self.replaced.is_empty() && self.removed.is_empty()
    }
}

/// The directions a joined track may take (Weak gloss, #3498): the
/// stricter of `frozen` and the rule each merged track was laid with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlossDirections {
    /// The corner rule when the route started.
    pub frozen: CornerMode,
    /// The corner rule each selected track was laid with, by uuid.
    pub per_track: BTreeMap<Uuid, CornerMode>,
}

/// How gloss may cut. The default is the board tool's: any angle, no extra
/// pins, not strict.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlossRules {
    /// `Some`: only directions the corner rules allow, exactly in nm, and
    /// no turn sharper than 90° at either end of a joined track.
    pub directions: Option<GlossDirections>,
    /// Points no corner may be cut at, on any layer.
    pub pinned: Vec<PointNm>,
    /// `Some`: no cut that gives the joined track a contact of its net that
    /// neither track had; the joined track keeps its edge clearance from
    /// the outline and the through cutouts (touching counts at 0); an
    /// unplated hole listing no copper layer is copper on every layer.
    pub strict: Option<StrictGloss>,
}

/// The board-edge clearance strict gloss holds each joined track to, as
/// the design rule check measures it for the track's net and layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StrictGloss {
    /// By the (net, [`layer_bit`](crate::layer_bit) mask) of a selected
    /// track.
    pub edge: BTreeMap<(u32, u32), i64>,
    /// For a net and layer `edge` does not hold: the widest any rule sets.
    pub widest_edge: i64,
}

impl StrictGloss {
    /// The edge clearance a track of `net` on `layers` keeps.
    pub fn edge_of(&self, net: u32, layers: u32) -> i64 {
        (self.edge.get(&(net, layers)).copied())
            .unwrap_or(self.widest_edge)
            .max(0)
    }
}

/// The board as glossing reads it while it works.
struct Work<'a, F> {
    board: &'a PcbBoard,
    /// The selected tracks as they are now.
    tracks: Vec<Segment>,
    /// Selected tracks merged away.
    gone: BTreeSet<Uuid>,
    obstacles: Vec<Obstacle>,
    keepouts: Vec<KeepoutArea>,
    clearance: F,
    rules: &'a GlossRules,
    /// The corner rule each selected track keeps: a kept track takes the
    /// stricter of its own and the merged one's.
    laid: BTreeMap<Uuid, CornerMode>,
    /// The board outline and through cutouts, as zero-width strokes.
    edges: Vec<Shape>,
}

/// One corner cut: the track kept, the track merged into it, and the kept
/// track as it becomes.
struct Cut {
    keep: usize,
    drop: usize,
    joined: Segment,
}

/// Gloss the tracks `selected` names on `board`. `clearance(a, b)` is the gap
/// nets `a` and `b` need between them. Deterministic: corners are tried in
/// order of their layer and position.
pub fn gloss<F: Fn(u32, u32) -> i64>(
    board: &PcbBoard,
    selected: &BTreeSet<Uuid>,
    clearance: F,
) -> Glossed {
    gloss_with(board, selected, clearance, &GlossRules::default())
}

/// [`gloss`] under `rules`.
pub fn gloss_with<F: Fn(u32, u32) -> i64>(
    board: &PcbBoard,
    selected: &BTreeSet<Uuid>,
    clearance: F,
    rules: &GlossRules,
) -> Glossed {
    let tracks = board
        .segments
        .iter()
        .filter(|s| selected.contains(&s.uuid))
        .filter(|s| layer_mask(std::iter::once(s.layer.as_str())) != 0)
        .filter(|s| track_shape(s).is_ok())
        .cloned()
        .collect();
    let mut obstacles = copper_obstacles(board);
    let mut edges = Vec::new();
    if rules.strict.is_some() {
        obstacles.extend(unplated_holes(board));
        edges = board_edges(board);
    }
    let laid = rules
        .directions
        .as_ref()
        .map(|d| d.per_track.clone())
        .unwrap_or_default();
    let mut work = Work {
        board,
        tracks,
        gone: BTreeSet::new(),
        obstacles,
        keepouts: keepout_areas(board),
        clearance,
        rules,
        laid,
        edges,
    };
    while let Some(cut) = work.next_cut() {
        work.apply(cut);
    }
    let replaced = work
        .tracks
        .into_iter()
        .filter(|s| {
            board
                .segments
                .iter()
                .any(|old| old.uuid == s.uuid && old != s)
        })
        .collect();
    Glossed {
        replaced,
        removed: work.gone.into_iter().collect(),
    }
}

/// An unplated hole that lists no copper layer, as copper of no net on
/// every layer (its pad shape): a footprint's pad or a free pad, as the
/// design rule check reads holes.
fn unplated_holes(board: &PcbBoard) -> Vec<Obstacle> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            out.extend(bare_hole(footprint, pad, item));
        }
    }
    let frame = free_pad_frame();
    for pad in &board.free.pads {
        out.extend(bare_hole(&frame, pad, ItemRef::FreePad(pad.uuid)));
    }
    out
}

/// `pad` of `footprint` as obstacles on every layer, when it is an
/// unplated hole listing no copper layer: its pad shape and its drill, so
/// a pad smaller than its drill blocks as the hole the DRC measures.
fn bare_hole(footprint: &Footprint, pad: &Pad, item: ItemRef) -> Vec<Obstacle> {
    if !is_bare_hole(pad) {
        return Vec::new();
    }
    [pad_shape(footprint, pad).ok(), drill_cut(footprint, pad)]
        .into_iter()
        .flatten()
        .map(|shape| Obstacle {
            item,
            net: 0,
            layers: u32::MAX,
            copper: Copper::Shape(shape),
        })
        .collect()
}

/// The hole `pad`'s drill cuts, as the drill file, the pour fill and the
/// DRC read it ([`pad_hole_shape`]: an older oval drill with no exact slot
/// runs along the pad); a faulty or unreadable slot, a disc of the drill at
/// the pad's centre; `None` without a drill.
fn drill_cut(footprint: &Footprint, pad: &Pad) -> Option<Shape> {
    let drill = pad.drill.as_ref().filter(|d| d.diameter > 0.0)?;
    if let Ok(hole) = pad_hole_shape(footprint, pad) {
        return hole;
    }
    Some(Shape::Disc {
        center: pad_world_center(footprint, pad).ok()?,
        radius: mm_to_nm(drill.diameter, "pad drill").ok()? / 2,
    })
}

/// The board outline and its through cutouts as zero-width strokes, edge
/// by edge, each ring closed.
fn board_edges(board: &PcbBoard) -> Vec<Shape> {
    let mut rings: Vec<Vec<Point>> = vec![board.outline.clone()];
    rings.extend(
        board
            .cutouts()
            .iter()
            .filter(|cutout| cutout.through)
            .map(|cutout| cutout.boundary.clone()),
    );
    let mut edges = Vec::new();
    for ring in rings.iter().filter(|r| r.len() >= 2) {
        let points: Vec<PointNm> = ring
            .iter()
            .filter_map(|&p| PointNm::from_mm(p, "board edge").ok())
            .collect();
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            edges.push(Shape::Capsule { a, b, radius: 0 });
        }
    }
    edges
}

/// How strict a corner rule is: 90° strictest, then 45°, then any angle.
fn strictness(mode: CornerMode) -> u8 {
    match mode {
        CornerMode::Ortho90 => 0,
        CornerMode::Angle45Start | CornerMode::Angle45End => 1,
        CornerMode::FreeAngle => 2,
    }
}

fn stricter(a: CornerMode, b: CornerMode) -> CornerMode {
    if strictness(b) < strictness(a) { b } else { a }
}

/// Whether a track from `from` to `to` runs in a direction `mode` lays,
/// exactly in nm.
fn direction_allowed(mode: CornerMode, from: PointNm, to: PointNm) -> bool {
    let (dx, dy) = ((to.x - from.x).abs(), (to.y - from.y).abs());
    match strictness(mode) {
        0 => dx == 0 || dy == 0,
        1 => dx == 0 || dy == 0 || dx == dy,
        _ => true,
    }
}

impl<F: Fn(u32, u32) -> i64> Work<'_, F> {
    fn apply(&mut self, cut: Cut) {
        let gone = self.tracks[cut.drop].uuid;
        let kept = cut.joined.uuid;
        if let (Ok(shape), Some(slot)) = (
            track_shape(&cut.joined),
            self.obstacles
                .iter_mut()
                .find(|o| o.item == ItemRef::Track(kept)),
        ) {
            slot.copper = Copper::Shape(shape);
        }
        self.obstacles.retain(|o| o.item != ItemRef::Track(gone));
        // The kept track keeps the stricter rule of the two (#3498).
        if let Some(gone_rule) = self.laid.remove(&gone) {
            let rule = self.laid.get(&kept).copied().unwrap_or(gone_rule);
            self.laid.insert(kept, stricter(rule, gone_rule));
        }
        self.tracks[cut.keep] = cut.joined;
        self.tracks.remove(cut.drop);
        self.gone.insert(gone);
    }

    /// The first corner that can be cut.
    fn next_cut(&self) -> Option<Cut> {
        let ends = self.end_counts();
        let mut corners: BTreeMap<(String, PointNm), Vec<usize>> = BTreeMap::new();
        for (i, s) in self.tracks.iter().enumerate() {
            for (p, _) in ends_of(s) {
                corners.entry((s.layer.clone(), p)).or_default().push(i);
            }
        }
        corners.into_iter().find_map(|((layer, at), meeting)| {
            let [keep, drop] = meeting[..] else {
                return None;
            };
            let free = ends.get(&(layer.clone(), at)).copied() == Some(2);
            free.then(|| self.cut_at(&layer, at, keep, drop)).flatten()
        })
    }

    /// The cut at the corner `at` where tracks `keep` and `drop` meet, when
    /// the joined track would be clear.
    fn cut_at(&self, layer: &str, at: PointNm, keep: usize, drop: usize) -> Option<Cut> {
        let (a, b) = (&self.tracks[keep], &self.tracks[drop]);
        let alike = a.net == b.net
            && a.width == b.width
            && a.attributes == b.attributes
            && a.unknown_columns == b.unknown_columns;
        if keep == drop || !alike || self.pinned(layer, at) {
            return None;
        }
        let (from, _) = far_end(a, at)?;
        let (to_nm, to) = far_end(b, at)?;
        if from == to_nm || !self.keeps_direction(a, b, from, to_nm) {
            return None;
        }
        let joined = rejoined(a, at, to);
        let shape = track_shape(&joined).ok()?;
        let layers = layer_mask(std::iter::once(layer));
        let merged = [ItemRef::Track(a.uuid), ItemRef::Track(b.uuid)];
        if self.strands_contact(a, b, &shape, layers, &merged)
            || self.leaves_edge(&shape, a.net, layers)
        {
            return None;
        }
        let blocked = clashes(
            &shape,
            NewCopper::Route,
            a.net,
            layers,
            &self.obstacles,
            &self.clearance,
            |item| merged.contains(&item),
        ) || self
            .keepouts
            .iter()
            .any(|k| k.bars(NewCopper::Route, layers, &shape));
        (!blocked).then_some(Cut { keep, drop, joined })
    }

    /// Whether the joined track from `from` to `to` keeps the corner rules
    /// (Weak only): the stricter of the frozen rule and those `a` and `b`
    /// were laid with, and no turn sharper than 90° with a track ending
    /// where it ends.
    fn keeps_direction(&self, a: &Segment, b: &Segment, from: PointNm, to: PointNm) -> bool {
        let Some(directions) = &self.rules.directions else {
            return true;
        };
        let laid = |s: &Segment| self.laid.get(&s.uuid).copied();
        let mode = [laid(a), laid(b)]
            .into_iter()
            .flatten()
            .fold(directions.frozen, stricter);
        if !direction_allowed(mode, from, to) {
            return false;
        }
        let merged = [a.uuid, b.uuid];
        !self.turns_sharply(&a.layer, from, to, &merged)
            && !self.turns_sharply(&a.layer, to, from, &merged)
    }

    /// Whether a track or copper arc of `layer` ending at `end` (not one of
    /// `merged`) turns sharper than 90° from a track running from `end` to
    /// `other`. On a pad, free pad or via the tracks meet on copper, not at
    /// a bend: no turn there; a pinned point in free space (a route's start
    /// or end) is a bend like any other. An arc leaves `end` towards its
    /// middle point.
    fn turns_sharply(&self, layer: &str, end: PointNm, other: PointNm, merged: &[Uuid]) -> bool {
        if self.on_pad_or_via(layer, end) {
            return false;
        }
        let out = (other.x - end.x, other.y - end.y);
        let sharp = |towards: PointNm| {
            let back = (towards.x - end.x, towards.y - end.y);
            i128::from(out.0) * i128::from(back.0) + i128::from(out.1) * i128::from(back.1) > 0
        };
        let live = self.board.segments.iter().filter(|s| {
            !self.gone.contains(&s.uuid) && !self.tracks.iter().any(|w| w.uuid == s.uuid)
        });
        let by_track = live
            .chain(self.tracks.iter())
            .filter(|s| s.layer == layer && !merged.contains(&s.uuid))
            .filter_map(|s| far_end(s, end))
            .any(|(far, _)| sharp(far));
        let by_arc = (self.board.free.arcs.iter())
            .filter(|arc| arc.layer == layer)
            .filter(|arc| {
                [arc.start, arc.end]
                    .iter()
                    .any(|&p| PointNm::from_mm(p, "arc end").ok() == Some(end))
            })
            .filter_map(|arc| PointNm::from_mm(arc.mid, "arc middle").ok())
            .any(sharp);
        by_track || by_arc
    }

    /// Whether copper of the route's net that touches `a` or `b` (a branch
    /// ending mid-track, a via or pad on it, an area) would no longer touch
    /// the `joined` track that replaces them: the cut would leave it loose.
    /// Strict: also whether the joined track would touch copper of its net
    /// that neither touched (a new contact).
    fn strands_contact(
        &self,
        a: &Segment,
        b: &Segment,
        joined: &Shape,
        layers: u32,
        merged: &[ItemRef; 2],
    ) -> bool {
        let (Ok(shape_a), Ok(shape_b)) = (track_shape(a), track_shape(b)) else {
            return true;
        };
        let strict = self.rules.strict.is_some();
        self.obstacles.iter().any(|o| {
            if o.net != a.net || o.layers & layers == 0 || merged.contains(&o.item) {
                return false;
            }
            let before = o.near(&shape_a, 0) || o.near(&shape_b, 0);
            let after = o.near(joined, 0);
            (before && !after) || (strict && after && !before)
        })
    }

    /// Strict: whether `shape` of `net` on `layers` comes closer to the
    /// board edge or a through cutout than its own edge clearance (as the
    /// design rule check measures it), touching counted even at 0.
    fn leaves_edge(&self, shape: &Shape, net: u32, layers: u32) -> bool {
        let Some(strict) = &self.rules.strict else {
            return false;
        };
        let gap = strict.edge_of(net, layers);
        // The edge check's own measure, exact in nm: touching or a gap
        // under the limit (a gap of exactly the limit is not), so gloss is
        // never laxer than the check.
        self.edges
            .iter()
            .any(|edge| shape.overlaps(edge) || shape.separation(edge).is_under(gap))
    }

    /// How many track and arc ends of the board, the glossed tracks as they
    /// are now, lie at each point of each layer.
    fn end_counts(&self) -> BTreeMap<(String, PointNm), usize> {
        let mut counts = BTreeMap::new();
        let untouched = self.board.segments.iter().filter(|s| {
            !self.gone.contains(&s.uuid) && !self.tracks.iter().any(|w| w.uuid == s.uuid)
        });
        for s in untouched.chain(self.tracks.iter()) {
            for (p, _) in ends_of(s) {
                *counts.entry((s.layer.clone(), p)).or_insert(0) += 1;
            }
        }
        for arc in &self.board.free.arcs {
            for p in [arc.start, arc.end] {
                if let Ok(p) = PointNm::from_mm(p, "arc end") {
                    *counts.entry((arc.layer.clone(), p)).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    /// Whether a pad, free pad or via of any net, or a pinned point, holds
    /// `at` on `layer`: a corner there is a connection, not a bend.
    fn pinned(&self, layer: &str, at: PointNm) -> bool {
        self.rules.pinned.contains(&at) || self.on_pad_or_via(layer, at)
    }

    /// Whether a pad, free pad or via of any net holds `at` on `layer`.
    fn on_pad_or_via(&self, layer: &str, at: PointNm) -> bool {
        let layers = layer_mask(std::iter::once(layer));
        let board = self.board;
        let in_via = board.vias.iter().any(|via| {
            via_layers(via) & layers != 0 && via_shape(via).is_ok_and(|s| s.contains(at, 0))
        });
        let frame = free_pad_frame();
        let in_free_pad = board.free.pads.iter().any(|pad| {
            pad_layers(&frame, pad) & layers != 0
                && pad_shape(&frame, pad).is_ok_and(|s| s.contains(at, 0))
        });
        in_via
            || in_free_pad
            || board.footprints.iter().any(|footprint| {
                footprint.pads.iter().any(|pad| {
                    pad_layers(footprint, pad) & layers != 0
                        && pad_shape(footprint, pad).is_ok_and(|s| s.contains(at, 0))
                })
            })
    }
}

/// The ends of `s` in nm, with the model point each came from.
fn ends_of(s: &Segment) -> Vec<(PointNm, Point)> {
    [s.start, s.end]
        .into_iter()
        .filter_map(|p| PointNm::from_mm(p, "track end").ok().map(|nm| (nm, p)))
        .collect()
}

/// The end of `s` that is not `at`.
fn far_end(s: &Segment, at: PointNm) -> Option<(PointNm, Point)> {
    match ends_of(s)[..] {
        [p, q] if p.0 == at => Some(q),
        [p, q] if q.0 == at => Some(p),
        _ => None,
    }
}

/// `s` with its end at `at` moved to `to`: the uuid, width, layer and net
/// stay, and so does which field holds which end.
fn rejoined(s: &Segment, at: PointNm, to: Point) -> Segment {
    let mut joined = s.clone();
    if PointNm::from_mm(s.start, "track.start").ok() == Some(at) {
        joined.start = to;
    } else {
        joined.end = to;
    }
    joined
}

#[cfg(test)]
#[path = "gloss_tests.rs"]
mod tests;
