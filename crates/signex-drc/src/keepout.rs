//! The keepout check (#2234): what a board-sketch keepout, or a keepout
//! drawn on the board (#2373, `Zone::as_keepout`), forbids, found inside it
//! on a layer it covers. Any net counts, net 0 included: a
//! keepout keeps out copper, not a net. A keepout drawn on the board is read
//! over the area its zone holds, as picking reads it (#4345): a
//! self-crossing outline as all it encloses, its holes open.
//!
//! - `no_routing` forbids tracks; `no_vias` vias; `no_copper` tracks, vias
//!   and pads; `no_smd_pads` surface pads and `no_th_pads` drilled pads
//!   (#4355); `no_drilling` vias and drilled pads, on every layer the
//!   keepout covers; `no_components` a footprint whose body meets the
//!   keepout on its own side's outer copper layer. A copper arc counts as a
//!   track and a free pad as a pad (#2373). A footprint's own keepout
//!   (#4355) forbids its own pads too, not its own body.
//! - `no_pours` and `no_copper` forbid solid copper zones (a Fill, a Solid
//!   Region, a teardrop) of any net whose area overlaps the keepout's on a
//!   shared layer (#4356), and so the stored fill of a pour that holds its
//!   source file's fill (#4575), which nothing cut. A pour filled here is
//!   not tested: its fill is cut by the keepout. A keepout that forbids no
//!   kind is listed as not checked.
//!
//! One violation per keepout and item, however many kinds forbid it. A
//! keepout whose boundary does not convert, and a footprint body a
//! `no_components` keepout needs that does not, are reported as unchecked
//! (#2300); a track, via or pad that does not convert is already in the
//! copper index's `skipped`.

use std::cell::LazyCell;

use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_sketch::PcbKeepout;

use pcb_geom::{
    GeomError, ItemRef, PointNm, Polygon, RectNm, Rejected, Shape, Side, ZoneFills, checked_body,
    layer_bit, layer_mask, pad_pieces, pad_removed_layers, pad_shape, shape_meets_area,
    track_shape, via_pieces, via_removed_layers, via_shape,
};

use super::{KeepoutGap, SkippedKeepout, Violation, ViolationKind};
use crate::solid_zones::Solid;

/// What the keepout check found and what it could not check.
#[derive(Default)]
pub(super) struct Checked {
    pub(super) violations: Vec<Violation>,
    /// Footprint bodies that did not convert, once each.
    pub(super) bodies: Vec<Rejected>,
    pub(super) keepouts: Vec<SkippedKeepout>,
}

/// Every keepout violation of `board` with its pours' `fills`, unsorted,
/// and what was not checked.
pub(super) fn check(board: &PcbBoard, fills: &ZoneFills) -> Checked {
    let mut out = Checked::default();
    // Keepouts drawn on the board (#2373) are checked like the sketch's,
    // over the area their zone holds as picking reads it (#4345), one
    // reading with the router and the obstacle checks (#4349).
    let keepouts = pcb_geom::board_keepouts(board);
    let copper = LazyCell::new(|| copper_of(board));
    // The solid copper zones, read once for all keepouts as the solid zone
    // check reads them (#4356); one that does not convert is reported there.
    // The stored fills (#4575) with them: copper no keepout cut.
    let solids = LazyCell::new(|| {
        let mut solids = crate::solid_zones::solids(board).0;
        solids.extend(crate::stored_fills::solids(board, fills));
        solids
    });
    for (keepout, areas) in &keepouts {
        // One with no copper layer forbids nothing this check sees, as
        // before; one on copper that forbids no kind is said (#4355).
        let on_copper = keepout.layers.iter().any(|layer| layer.copper().is_some());
        if on_copper && keepout.forbids.is_empty() {
            out.keepouts.push(SkippedKeepout {
                keepout: keepout.uuid,
                reason: KeepoutGap::KeepsNothing,
            });
            continue;
        }
        match Area::of(keepout, areas) {
            Ok(Some(area)) => area.check(board, &copper, &solids, &mut out),
            Ok(None) => {}
            Err(error) => out.keepouts.push(SkippedKeepout {
                keepout: keepout.uuid,
                reason: KeepoutGap::Geometry(error),
            }),
        }
    }
    out
}

/// A layer mask and the shape on those layers.
type Piece = (u32, Shape);

/// What an item is to a keepout.
enum Of {
    Track,
    /// A copper arc, a piece per chord: one finding, at the first chord that
    /// meets the keepout.
    Arc,
    Via,
    Pad,
}

/// A track, copper arc, via or pad as the keepouts meet it. Made once for
/// all of them: a board can hold hundreds of keepouts (#4139).
struct Copper {
    of: Of,
    item: ItemRef,
    net: u32,
    /// Its copper at its size on each layer (#2401), the bare barrel where
    /// its ring was removed (#3499).
    pieces: Vec<Piece>,
    /// The layers its ring was removed on.
    removed: u32,
    /// What a drilled item is on every other layer: its base shape.
    drilled: Option<Piece>,
    bounds: RectNm,
}

impl Copper {
    /// `None` when nothing of the item converts.
    fn new(
        of: Of,
        (item, net): (ItemRef, u32),
        pieces: Vec<Piece>,
        removed: u32,
        drilled: Option<Shape>,
    ) -> Option<Self> {
        let drilled = drilled.map(|shape| (!removed, shape));
        let bounds = (pieces.iter().chain(&drilled))
            .map(|(_, shape)| shape.aabb())
            .reduce(|a, b| a.union(&b))?;
        Some(Copper {
            of,
            item,
            net,
            pieces,
            removed,
            drilled,
            bounds,
        })
    }

    /// A pad of `footprint`.
    fn of_pad(footprint: &Footprint, pad: &Pad, item: ItemRef) -> Option<Self> {
        let hole = (pad.drill.as_ref()).and_then(|_| pad_shape(footprint, pad).ok());
        Self::new(
            Of::Pad,
            (item, pad.net_number()),
            pad_pieces(footprint, pad).unwrap_or_default(),
            pad_removed_layers(footprint, pad),
            hole,
        )
    }
}

/// Every track, copper arc, via and pad of `board`, free pads (#2373) in the
/// board's own frame.
fn copper_of(board: &PcbBoard) -> Vec<Copper> {
    let tracks = board.segments.iter().filter_map(|segment| {
        let layers = layer_mask(std::iter::once(segment.layer.as_str()));
        let pieces = vec![(layers, track_shape(segment).ok()?)];
        let named = (ItemRef::Track(segment.uuid), segment.net);
        Copper::new(Of::Track, named, pieces, 0, None)
    });
    let arcs = (board.free.arcs.iter())
        .filter(|arc| pcb_geom::arc_is_copper(arc))
        .filter_map(|arc| {
            let layers = layer_mask(std::iter::once(arc.layer.as_str()));
            let chords = pcb_geom::arc_shapes(arc).unwrap_or_default();
            let pieces = chords.into_iter().map(|shape| (layers, shape)).collect();
            Copper::new(Of::Arc, (ItemRef::Arc(arc.uuid), arc.net), pieces, 0, None)
        });
    let vias = board.vias.iter().filter_map(|via| {
        let pieces = via_pieces(via).unwrap_or_default();
        let named = (ItemRef::Via(via.uuid), via.net);
        let removed = via_removed_layers(via);
        Copper::new(Of::Via, named, pieces, removed, via_shape(via).ok())
    });
    let frame = signex_types::pcb_free::free_pad_frame();
    let free = (board.free.pads.iter())
        .filter_map(|pad| Copper::of_pad(&frame, pad, ItemRef::FreePad(pad.uuid)));
    let pads = board.footprints.iter().flat_map(|footprint| {
        footprint.pads.iter().filter_map(move |pad| {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            Copper::of_pad(footprint, pad, item)
        })
    });
    tracks
        .chain(arcs)
        .chain(vias)
        .chain(free)
        .chain(pads)
        .collect()
}

/// A keepout in nm with the copper layers it covers.
struct Area<'a> {
    keepout: &'a PcbKeepout,
    /// What it keeps copper out of: a sketch keepout's boundary as drawn; a
    /// keepout zone's area as picking reads it, holes open (#4345).
    areas: &'a [Polygon],
    bounds: RectNm,
    /// Bit mask of the copper layers listed (see `pcb_geom::layer_bit`).
    layers: u32,
}

impl<'a> Area<'a> {
    /// `Ok(None)` for a keepout with no copper layer or no corner: it can
    /// forbid nothing this check sees. An error for a corner the geometry
    /// cannot hold, and for a keepout zone with no area (Caner 2026-12-27:
    /// it keeps nothing out, with a note): the keepout is not checked, and
    /// the run says so. `areas` is what `pcb_geom::board_keepouts` gives
    /// it: a sketch keepout's boundary as drawn (never empty), a keepout
    /// zone's area (empty for no area).
    fn of(
        keepout: &'a PcbKeepout,
        areas: &'a Result<Vec<Polygon>, GeomError>,
    ) -> Result<Option<Self>, GeomError> {
        let layers = keepout
            .layers
            .iter()
            .filter_map(|layer| layer.copper())
            .fold(0, |mask, layer| mask | 1 << layer_bit(layer));
        if layers == 0 {
            return Ok(None);
        }
        let areas = match areas {
            Ok(areas) if areas.is_empty() => return Err(GeomError::NoArea),
            Ok(areas) => areas.as_slice(),
            Err(error) => return Err(*error),
        };
        let corners = areas.iter().flat_map(|area| area.outer.iter().copied());
        let Some(bounds) = RectNm::bounding(corners) else {
            return Ok(None);
        };
        Ok(Some(Area {
            keepout,
            areas,
            bounds,
            layers,
        }))
    }

    fn check(&self, board: &PcbBoard, copper: &[Copper], solids: &[Solid], out: &mut Checked) {
        let near = copper.iter().filter(|c| c.bounds.intersects(&self.bounds));
        for item in near {
            if let Some((shared, aabb)) = self.forbidden(item) {
                self.record(item.item, item.net, shared, aabb, &mut out.violations);
            }
        }
        if self.keepout.forbids.no_components {
            self.check_bodies(board, out);
        }
        if self.keepout.forbids.forbids_pour() {
            self.check_solids(solids, out);
        }
    }

    /// The solid copper zones (a Fill, a Solid Region or a teardrop: a zone
    /// that is neither a pour nor a rule area) and the stored fills (#4575)
    /// whose area overlaps the keepout's on a layer they share (#4356), any
    /// net. Holes in either are open. A pour filled here is not tested: its
    /// fill is cut by the keepout.
    fn check_solids(&self, solids: &[Solid], out: &mut Checked) {
        // Below a thousandth of a square micrometre an overlap is the
        // boolean op's rounding along a shared edge, not copper: an edge or
        // a corner that only touches is no finding. In area, never on the
        // coordinates.
        const LEAST_TWICE_AREA_NM2: i128 = 2_000;
        for solid in solids {
            let shared = solid.layers & self.layers;
            let box_meets = || {
                let corners = (solid.pieces.iter()).flat_map(|p| p.outer.iter().copied());
                RectNm::bounding(corners).is_some_and(|b| b.intersects(&self.bounds))
            };
            if shared == 0 || !box_meets() {
                continue;
            }
            let overlap: Vec<Polygon> = pcb_geom::intersection(&solid.pieces, self.areas)
                .into_iter()
                .filter(|piece| piece.twice_area() > LEAST_TWICE_AREA_NM2)
                .collect();
            let corners = overlap.iter().flat_map(|p| p.outer.iter().copied());
            if let Some(aabb) = RectNm::bounding(corners) {
                self.record(solid.item, solid.net, shared, aabb, &mut out.violations);
            }
        }
    }

    /// The footprints whose body meets the keepout on their side's outer
    /// copper layer. A footprint's own keepout (#4355) does not flag its
    /// own body, which it was drawn under; its own pads it does.
    fn check_bodies(&self, board: &PcbBoard, out: &mut Checked) {
        let owner = board.keepout_owner(self.keepout.uuid).map(|fp| fp.uuid);
        for footprint in (board.footprints.iter()).filter(|fp| Some(fp.uuid) != owner) {
            let side = match Side::of_layer(&footprint.layer) {
                Side::Top => CopperLayer::Top,
                Side::Bottom => CopperLayer::Bottom,
            };
            let item = ItemRef::Footprint(footprint.uuid);
            // The courtyard outline, its display stroke left out.
            match checked_body(footprint) {
                Ok(body) => {
                    if let Some((shared, aabb)) = self.hit(1 << layer_bit(side), &body) {
                        self.record(item, 0, shared, aabb, &mut out.violations);
                    }
                }
                // Once per footprint, however many keepouts needed it.
                Err(error) if !out.bodies.iter().any(|r| r.item == item) => {
                    out.bodies.push(Rejected { item, error });
                }
                Err(_) => {}
            }
        }
    }

    /// The layers `copper` breaks the keepout on and the box of what does;
    /// `None` when the keepout does not forbid it or it stays clear.
    fn forbidden(&self, copper: &Copper) -> Option<(u32, RectNm)> {
        let forbids = self.keepout.forbids;
        let drilled = (copper.drilled.as_ref()).filter(|_| forbids.no_drilling);
        let mut hits = (copper.pieces.iter().chain(drilled))
            .filter_map(|(layers, shape)| self.hit(*layers, shape));
        let all = |a: (u32, RectNm), b: (u32, RectNm)| (a.0 | b.0, a.1.union(&b.1));
        // One rule per kind, shared with the router and the obstacle list
        // (#4355). A pad is a surface pad or a drilled one by its hole.
        match copper.of {
            Of::Track | Of::Arc if !forbids.forbids_track() => None,
            Of::Track | Of::Arc => hits.next(),
            Of::Via if forbids.forbids_via() => hits.reduce(all),
            Of::Pad if forbids.forbids_pad(copper.drilled.is_some()) => hits.reduce(all),
            Of::Pad if forbids.no_drilling => {
                // Drilled only: the barrel where the ring was removed, its
                // base shape elsewhere.
                let barrel = (copper.pieces.iter()).map(|(on, shape)| (on & copper.removed, shape));
                barrel
                    .chain(drilled.map(|(on, shape)| (*on, shape)))
                    .filter_map(|(layers, shape)| self.hit(layers, shape))
                    .reduce(all)
            }
            Of::Via | Of::Pad => None,
        }
    }

    /// The layers `shape`, on `layers`, meets the keepout on, and its box.
    fn hit(&self, layers: u32, shape: &Shape) -> Option<(u32, RectNm)> {
        let shared = layers & self.layers;
        let aabb = shape.aabb();
        let meets = || (self.areas.iter()).any(|area| shape_meets_area(shape, area));
        if shared == 0 || !aabb.intersects(&self.bounds) || !meets() {
            return None;
        }
        Some((shared, aabb))
    }

    fn record(
        &self,
        item: ItemRef,
        net: u32,
        shared: u32,
        aabb: RectNm,
        found: &mut Vec<Violation>,
    ) {
        found.push(Violation {
            kind: ViolationKind::Keepout,
            items: vec![item],
            nets: (net, net),
            layers: shared,
            at: PointNm::new(
                aabb.min.x + (aabb.max.x - aabb.min.x) / 2,
                aabb.min.y + (aabb.max.y - aabb.min.y) / 2,
            ),
            measured_nm: 0,
            required_nm: 0,
            keepout: Some(self.keepout.uuid),
            rule: None,
            length_group: None,
            courtyard: None,
        });
    }
}
