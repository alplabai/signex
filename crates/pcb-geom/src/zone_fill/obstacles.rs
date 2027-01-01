//! What a pour's fill keeps clear of (#2216): other nets' copper on its
//! layer grown by the clearance (drawings and strings on copper, of no net,
//! included: #2883; footprints' copper drawings, of their pad's net:
//! #2912), keepouts grown by the clearance too (#4419), pour cutouts as
//! drawn (#2871), the fills of other nets' pours filled before it, the
//! pockets that cut into its layer (#3206), and the drill of every unplated
//! hole, pads and the board sketch's mounting holes alike, on every layer
//! and for every net (#4416), and of every plated pad on the layers where
//! it has no land (#4518).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::PcbLayer;

use super::splice::rings;
use super::{ZoneFill, ring_nm, zone_area, zone_area_pieces};
use crate::bare_hole::{is_unplated, landless_layers};
use crate::copper::{layer_mask, pad_pieces, pieces_on, via_pieces};
use crate::drawn_copper::drawn_copper;
use crate::drill_slot::pad_hole_shape;
use crate::footprint_copper::footprint_drawn_copper;
use crate::free::arc_shapes;
use crate::index::track_shape;
use crate::pocket_copper::pocket_copper;
use crate::rect::RectNm;
use crate::region::{Polygon, chord_sag, offset, twice_signed_area};
use crate::shape::Shape;
use crate::units::{PointNm, mm_to_nm};

/// Points per quarter turn of a round obstacle's clearance ring.
const OBSTACLE_ARC_STEPS: usize = 8;

/// What a pour on `layers` must stay clear of.
pub(super) struct Obstacles<'a> {
    pub board: &'a PcbBoard,
    pub zone: &'a Zone,
    pub layers: u32,
    pub clearance: i64,
    /// Nothing outside this rectangle can reach the fill.
    pub reach: RectNm,
    /// The fills of the pours filled before this one (a higher priority).
    pub earlier: &'a [&'a ZoneFill],
    /// Earlier fills already grown, in this fill run or the one before.
    pub grown: &'a GrownFills,
}

/// The rings of earlier fills grown by a distance, kept for a fill run
/// (#3946) and handed on to the next refill by [`GrownByLayer`] (#4136):
/// every pour on a layer grows the fills before it, so a big plane's fill
/// was grown again for each later pour that it reaches. The
/// key, the distance and the ring, is the offset's whole input, so a kept
/// result is the one the offset would give again, on an earlier version of
/// the board too (#4139).
#[derive(Default)]
pub(super) struct GrownFills {
    done: RefCell<GrownByDistance>,
}

/// Mean width, in nm, up to which an opening is a remnant of rounding.
const REMNANT_NM: f64 = 4.0;

/// Whether `ring` is a hair the polygon library leaves along the edge of a
/// ring with corners a few nm apart when it offsets it. As an opening in the
/// cleared area it would let a pour touch the copper it keeps clear of;
/// closed, it only keeps the pour away.
fn is_remnant(ring: &[PointNm]) -> bool {
    let round: f64 = (ring.iter().zip(ring.iter().cycle().skip(1)))
        .map(|(a, b)| ((b.x - a.x) as f64).hypot((b.y - a.y) as f64))
        .sum();
    twice_signed_area(ring).unsigned_abs() as f64 <= REMNANT_NM * round
}

/// `areas` less every ring that [`is_remnant`].
pub(super) fn without_remnants(areas: Vec<Polygon>) -> Vec<Polygon> {
    (areas.into_iter())
        .filter(|area| !is_remnant(&area.outer))
        .map(|mut area| {
            area.holes.retain(|hole| !is_remnant(hole));
            area
        })
        .collect()
}

/// The areas grown by each distance, by the ring each was grown from.
pub(super) type GrownByDistance = HashMap<i64, HashMap<Arc<[PointNm]>, Arc<[Polygon]>>>;

/// What the fills of each layer were grown to, in the order of the plan's
/// layers, for the refill after the next edit (#4136): the rings that edit
/// leaves alone are not grown again. It follows from the fills, so two
/// boards' fills are equal whatever is kept here.
#[derive(Clone, Default)]
pub(super) struct GrownByLayer(Arc<[GrownByDistance]>);

impl GrownByLayer {
    pub(super) fn new(layers: Vec<GrownByDistance>) -> Self {
        Self(layers.into())
    }

    pub(super) fn of(&self, layer: usize) -> GrownByDistance {
        self.0.get(layer).cloned().unwrap_or_default()
    }
}

impl PartialEq for GrownByLayer {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for GrownByLayer {}

impl fmt::Debug for GrownByLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rings: usize = (self.0.iter().flat_map(HashMap::values))
            .map(HashMap::len)
            .sum();
        write!(f, "GrownByLayer({rings} rings)")
    }
}

impl GrownFills {
    /// Starting from what an earlier fill run `kept`.
    pub(super) fn from_kept(kept: GrownByDistance) -> Self {
        Self {
            done: RefCell::new(kept),
        }
    }

    /// What to keep for the next run: what was grown of the rings of
    /// `fills`, and nothing of a fill that is gone.
    pub(super) fn kept_for(self, fills: &[ZoneFill]) -> GrownByDistance {
        let there: HashSet<&[PointNm]> = (fills.iter().flat_map(|fill| &fill.pieces))
            .flat_map(rings)
            .collect();
        let mut done = self.done.into_inner();
        for grown in done.values_mut() {
            grown.retain(|ring, _| there.contains(&**ring));
        }
        done.retain(|_, grown| !grown.is_empty());
        done
    }

    /// The area inside `ring` grown by `by`, or shrunk for a negative `by`.
    fn ring(&self, ring: &[PointNm], by: i64) -> Arc<[Polygon]> {
        let mut done = self.done.borrow_mut();
        let rings = done.entry(by).or_default();
        if let Some(grown) = rings.get(ring) {
            return Arc::clone(grown);
        }
        let grown = offset(&[Polygon::new(ring.to_vec(), Vec::new())], by);
        let grown: Arc<[Polygon]> = without_remnants(grown).into();
        rings.insert(ring.into(), Arc::clone(&grown));
        grown
    }

    /// `piece` grown by `by`, right inside `reach`. The holes of a piece
    /// are apart, so each shrinks by itself; one outside `reach` is left
    /// closed.
    pub(super) fn piece(&self, piece: &Polygon, by: i64, reach: &RectNm) -> Vec<Polygon> {
        let in_reach = |ring: &[PointNm]| {
            RectNm::bounding(ring.iter().copied()).is_some_and(|b| b.intersects(reach))
        };
        let mut shrunk: Vec<Vec<PointNm>> = Vec::new();
        for hole in piece.holes.iter().filter(|hole| in_reach(hole)) {
            let areas = self.ring(hole, -by);
            // A hole runs clockwise, an outer ring the other way.
            shrunk.extend((areas.iter()).map(|a| a.outer.iter().rev().copied().collect()));
        }
        let mut grown = self.ring(&piece.outer, by).to_vec();
        // One ring grows into one area.
        if let Some(area) = grown.first_mut() {
            area.holes.extend(shrunk);
        }
        grown
    }
}

impl Obstacles<'_> {
    /// Whether copper of `net` is cleared: any net but the pour's own, and
    /// every net when the pour has none.
    fn clears(&self, net: u32) -> bool {
        self.zone.net == 0 || net != self.zone.net
    }

    /// `shape` grown by the clearance, if it can reach the fill. A
    /// rectangle's corners stay square (Caner, 2027-01-01): the void is the
    /// pad pushed out by the clearance, never nearer than it. Its straight
    /// sides take no chord sag; round shapes take theirs in the covering ring.
    fn grown(&self, shape: Shape) -> Option<Polygon> {
        let grown = shape.inflated_square(self.clearance);
        grown
            .aabb()
            .intersects(&self.reach)
            .then(|| Polygon::new(grown.covering_ring(OBSTACLE_ARC_STEPS), Vec::new()))
    }

    /// `areas` grown by the clearance, when they can reach the fill. The
    /// offset's rounded corners fall inside the true arc by at most the
    /// chord sag, so the offset adds it back.
    fn grown_areas(&self, areas: &[Polygon], out: &mut Vec<Polygon>) {
        let near: Vec<Polygon> = (self.near(areas).into_iter())
            .map(|i| areas[i].clone())
            .collect();
        if near.is_empty() {
            return;
        }
        out.extend(offset(&near, self.grown_by()));
    }

    /// The indices of `areas` that can reach the fill once grown.
    fn near(&self, areas: &[Polygon]) -> Vec<usize> {
        (areas.iter().enumerate())
            .filter(|(_, area)| {
                area.bounds()
                    .is_some_and(|b| b.inflate(self.clearance).intersects(&self.reach))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// How far an area grows: the clearance and the chord sag.
    fn grown_by(&self) -> i64 {
        self.clearance + chord_sag(self.clearance) + 2
    }

    pub(super) fn collect(&self) -> Vec<Polygon> {
        let mut out = Vec::new();
        // Pads and vias at their size on the pour's layer (#2401); free
        // pads (#2373) in the board's own frame.
        let frame = free_pad_frame();
        let pads = self
            .board
            .footprints
            .iter()
            .flat_map(|fp| fp.pads.iter().map(move |pad| (fp, pad)))
            .chain(self.board.free.pads.iter().map(|pad| (&frame, pad)));
        for (footprint, pad) in pads {
            // #4416: the pour clears an unplated pad's hole (as the drill
            // file cuts it) on every layer and for every net, its own too,
            // whatever copper the pad lists; its copper is handled below as
            // any pad's. #4518: so is a plated pad's hole on a layer of the
            // pour where the pad has no land (no size, or its ring removed):
            // the pour does not join it there.
            if is_unplated(pad) || landless_layers(footprint, pad) & self.layers != 0 {
                let hole = pad_hole_shape(footprint, pad).ok().flatten();
                out.extend(hole.and_then(|s| self.grown(s)));
            }
            if self.clears(pad.net_number()) {
                let pieces = pad_pieces(footprint, pad).unwrap_or_default();
                out.extend(pieces_on(pieces, self.layers).filter_map(|s| self.grown(s)));
            }
        }
        let on_layer = |name: &str| layer_mask(std::iter::once(name)) & self.layers != 0;
        for segment in &self.board.segments {
            if on_layer(&segment.layer) && self.clears(segment.net) {
                out.extend(track_shape(segment).ok().and_then(|s| self.grown(s)));
            }
        }
        for arc in &self.board.free.arcs {
            if on_layer(&arc.layer) && self.clears(arc.net) {
                let shapes = arc_shapes(arc).unwrap_or_default();
                out.extend(shapes.into_iter().filter_map(|s| self.grown(s)));
            }
        }
        // Drawings and strings on copper (#2883): copper of no net. A
        // footprint's copper drawing (#2912) has the net of the own pad it
        // touches, and a pour of that net runs over it.
        let footprints = footprint_drawn_copper(self.board);
        for drawn in drawn_copper(self.board).into_iter().chain(footprints) {
            if drawn.layers & self.layers != 0 && self.clears(drawn.net) {
                out.extend(self.grown(drawn.shape));
            }
        }
        for via in &self.board.vias {
            if self.clears(via.net) {
                let pieces = via_pieces(via).unwrap_or_default();
                out.extend(pieces_on(pieces, self.layers).filter_map(|s| self.grown(s)));
            }
        }
        self.zones(&mut out);
        self.earlier_fills(&mut out);
        self.sketch_keepouts(&mut out);
        self.mounting_holes(&mut out);
        self.pockets(&mut out);
        out
    }

    /// The board sketch's unplated mounting holes (#4416), their drill
    /// grown by the clearance on every layer, as the drill file cuts them.
    fn mounting_holes(&self, out: &mut Vec<Polygon>) {
        let Some(sketch) = &self.board.sketch else {
            return;
        };
        for hole in sketch.holes.iter().filter(|h| !h.plated) {
            let Ok(center) = PointNm::from_mm(hole.position, "hole.position") else {
                continue;
            };
            let Ok(diameter) = mm_to_nm(hole.drill, "hole.drill") else {
                continue;
            };
            if diameter != 0 {
                let radius = diameter.abs() / 2;
                out.extend(self.grown(Shape::Disc { center, radius }));
            }
        }
    }

    /// The pockets (#3206) that cut into the pour's layer, grown by the
    /// clearance: the board sketch's and the placed parts'. A pocket takes
    /// only the layers its depth reaches from its face; one the stack
    /// cannot place takes every layer (`crate::pocket_copper`).
    fn pockets(&self, out: &mut Vec<Polygon>) {
        let areas: Vec<Polygon> = self
            .board
            .cutouts()
            .iter()
            .filter(|c| pocket_copper(self.board, c).is_some_and(|p| p.reaches(self.layers)))
            .filter_map(|c| ring_nm(&c.boundary).filter(|r| r.len() >= 3))
            .map(|ring| Polygon::new(ring, Vec::new()))
            .collect();
        self.grown_areas(&areas, out);
    }

    /// Keepout zones on the pour's layer grown by the clearance (#4419),
    /// pour cutouts (#2871) as they are, and solid copper zones of other
    /// nets grown by the clearance.
    /// Other pours are cleared through their fills ([`Self::earlier_fills`]).
    fn zones(&self, out: &mut Vec<Polygon>) {
        for other in &self.board.zones {
            if other.is_pour() {
                continue;
            }
            if other.is_pour_cutout() {
                let on_layer = layer_mask(std::iter::once(other.layer.as_str())) & self.layers != 0;
                if on_layer && let Some(area) = ring_nm(&other.outline).filter(|r| r.len() >= 3) {
                    out.push(Polygon::new(area, Vec::new()));
                }
                continue;
            }
            if let Some(keepout) = other.as_keepout() {
                // #4345: the area the keepout holds, its holes open, so the
                // pour fills a keepout's hole (Caner, "a hole is a hole").
                // #4419: grown by the clearance, as other copper is, so the
                // copper keeps that gap from the keepout, its holes too.
                // Only a keepout that forbids pours or copper cuts the pour
                // (#4355); one that forbids only vias or tracks does not.
                if keepout.forbids.forbids_pour()
                    && self.keeps_out(&keepout.layers)
                    && let Some(pieces) = zone_area_pieces(other)
                {
                    self.grown_areas(&pieces, out);
                }
                continue;
            }
            let on_layer = layer_mask(std::iter::once(other.layer.as_str())) & self.layers != 0;
            if !on_layer || !self.clears(other.net) || other.is_rule_area() {
                continue;
            }
            if let Some(area) = zone_area(other).filter(|a| a.outer.len() >= 3) {
                // #4266: grown from all the zone encloses. The offset fills
                // by the positive rule, so a figure-eight drawn as one ring
                // would lose its smaller lobe (wound the other way).
                let pieces = crate::region::drawn_or_normalised(area);
                self.grown_areas(&pieces, out);
            }
        }
    }

    /// The fills of other nets' pours on the layer that filled before this
    /// one, grown by this pour's clearance (pour-to-pour clearance). A pour
    /// of the same net may overlap them. A ring grown before by the same
    /// distance is taken from `grown`.
    fn earlier_fills(&self, out: &mut Vec<Polygon>) {
        let by = self.grown_by();
        for fill in self.earlier {
            if fill.layers & self.layers == 0 || !self.clears(fill.net) {
                continue;
            }
            for at in self.near(&fill.pieces) {
                out.extend(self.grown.piece(&fill.pieces[at], by, &self.reach));
            }
        }
    }

    /// Board-sketch keepouts and the placed parts' own keepouts (#4355)
    /// that forbid copper or pours on the layer, grown by the clearance
    /// (#4419). One that forbids neither keeps nothing out.
    fn sketch_keepouts(&self, out: &mut Vec<Polygon>) {
        use std::borrow::Cow;
        // The sketch's are read as stored; only a part's, placed, is built.
        let sketch = (self.board.sketch.iter())
            .flat_map(|stored| stored.keepouts.iter())
            .map(Cow::Borrowed);
        let owned = (self.board.footprints.iter())
            .flat_map(|fp| fp.placed_keepouts())
            .map(Cow::Owned);
        for keepout in sketch.chain(owned) {
            if keepout.forbids.forbids_pour()
                && self.keeps_out(&keepout.layers)
                && let Some(area) = ring_nm(&keepout.boundary).filter(|r| r.len() >= 3)
            {
                // As for a solid zone (#4266): a figure-eight keeps both lobes.
                let pieces = crate::region::drawn_or_normalised(Polygon::new(area, Vec::new()));
                self.grown_areas(&pieces, out);
            }
        }
    }

    fn keeps_out(&self, layers: &[PcbLayer]) -> bool {
        layers.iter().any(|layer| {
            layer
                .copper()
                .is_some_and(|c| (1 << crate::copper::layer_bit(c)) & self.layers != 0)
        })
    }
}

#[cfg(test)]
#[path = "clearance_tests.rs"]
mod clearance_tests;

#[cfg(test)]
#[path = "bare_hole_tests.rs"]
mod bare_hole_tests;

#[cfg(test)]
#[path = "landless_tests.rs"]
mod landless_tests;
