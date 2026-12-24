//! What a pour's fill keeps clear of (#2216): other nets' copper on its
//! layer grown by the clearance (drawings and strings on copper, of no net,
//! included: #2883; footprints' copper drawings, of their pad's net:
//! #2912), keepouts and pour cutouts (#2871), and the fills of
//! other nets' pours filled before it, and the pockets that cut into its
//! layer (#3206).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::PcbLayer;

use super::{ZoneFill, ring_nm, zone_area};
use crate::copper::{layer_mask, pad_pieces, pieces_on, via_pieces};
use crate::drawn_copper::drawn_copper;
use crate::footprint_copper::footprint_drawn_copper;
use crate::free::arc_shapes;
use crate::index::track_shape;
use crate::pocket_copper::pocket_copper;
use crate::rect::RectNm;
use crate::region::{Polygon, chord_sag, offset};
use crate::shape::Shape;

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
    /// Earlier fills already grown in this fill run.
    pub grown: &'a GrownFills,
    /// The pours whose fill in `earlier` is another version's.
    pub replaced: &'a BTreeSet<usize>,
}

/// Earlier fills grown whole by a distance, kept for one fill run (#3946):
/// every pour on a layer grows the fills before it, so a big plane's fill
/// was grown again for each later pour that it reaches. Only a fill taken
/// whole is kept (that is where the reuse is), so the key, the fill (with
/// whether it is another version's) and the distance, is the offset's whole
/// input and a kept result is the one the offset would give again. A fill
/// taken in part is grown each time.
#[derive(Default)]
pub(super) struct GrownFills {
    done: RefCell<BTreeMap<(usize, bool, i64), Vec<Polygon>>>,
}

impl Obstacles<'_> {
    /// Whether copper of `net` is cleared: any net but the pour's own, and
    /// every net when the pour has none.
    fn clears(&self, net: u32) -> bool {
        self.zone.net == 0 || net != self.zone.net
    }

    /// `shape` grown by the clearance, if it can reach the fill.
    fn grown(&self, shape: Shape) -> Option<Polygon> {
        let grown = shape.inflated(self.clearance);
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
        self.pockets(&mut out);
        out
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

    /// Keepout zones and pour cutouts (#2871) on the pour's layer, as they
    /// are, and solid copper zones of other nets grown by the clearance.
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
                if self.keeps_out(&keepout.layers)
                    && let Some(area) = ring_nm(&keepout.boundary).filter(|r| r.len() >= 3)
                {
                    out.push(Polygon::new(area, Vec::new()));
                }
                continue;
            }
            let on_layer = layer_mask(std::iter::once(other.layer.as_str())) & self.layers != 0;
            if !on_layer || !self.clears(other.net) || other.is_rule_area() {
                continue;
            }
            if let Some(area) = zone_area(other).filter(|a| a.outer.len() >= 3) {
                self.grown_areas(std::slice::from_ref(&area), out);
            }
        }
    }

    /// The fills of other nets' pours on the layer that filled before this
    /// one, grown by this pour's clearance (pour-to-pour clearance). A pour
    /// of the same net may overlap them. A fill grown before by the same
    /// distance, from the same pieces, is taken from `grown`.
    fn earlier_fills(&self, out: &mut Vec<Polygon>) {
        let by = self.grown_by();
        for fill in self.earlier {
            if fill.layers & self.layers == 0 || !self.clears(fill.net) {
                continue;
            }
            let near = self.near(&fill.pieces);
            if near.is_empty() {
                continue;
            }
            if near.len() < fill.pieces.len() {
                let pieces: Vec<Polygon> = near.iter().map(|&i| fill.pieces[i].clone()).collect();
                out.extend(offset(&pieces, by));
                continue;
            }
            let mut done = self.grown.done.borrow_mut();
            let key = (fill.index, self.replaced.contains(&fill.index), by);
            let grown = (done.entry(key)).or_insert_with(|| offset(&fill.pieces, by));
            out.extend(grown.iter().cloned());
        }
    }

    /// Board-sketch keepouts that forbid copper or pours on the layer.
    fn sketch_keepouts(&self, out: &mut Vec<Polygon>) {
        let Some(sketch) = &self.board.sketch else {
            return;
        };
        for keepout in &sketch.keepouts {
            let forbids = keepout.forbids.no_copper || keepout.forbids.no_pours;
            if forbids
                && self.keeps_out(&keepout.layers)
                && let Some(area) = ring_nm(&keepout.boundary).filter(|r| r.len() >= 3)
            {
                out.push(Polygon::new(area, Vec::new()));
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
