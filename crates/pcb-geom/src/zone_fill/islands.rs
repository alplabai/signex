//! Island removal of a pour's fill (#2216): the pieces below the pour's
//! minimum island area, measured inside each piece's outline with its holes
//! not subtracted (#4322), and with `remove_dead_islands` the pieces that touch
//! no copper of the pour's net (dead copper). A pour with no net keeps its
//! islands under the second rule: no copper is "its net".

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_free::free_pad_frame;

use super::zone_area;
use crate::area_touch::{areas_meet, shape_meets_area};
use crate::bare_hole::landless_layers;
use crate::copper::{layer_mask, pad_pieces, pieces_on, via_pieces};
use crate::free::arc_shapes;
use crate::index::track_shape;
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::Shape;

/// Twice an area of one mm², in nm².
const TWICE_NM2_PER_MM2: f64 = 2.0e12;

/// Room for a box rounded to whole nm, so the box test before the exact
/// one never leaves out copper that touches.
const BOX_SLACK: i64 = 2;

/// `pieces` less the islands `zone`'s rules drop, and those.
pub(super) fn drop_islands(
    board: &PcbBoard,
    zone: &Zone,
    layers: u32,
    pieces: Vec<Polygon>,
) -> (Vec<Polygon>, Vec<Polygon>) {
    let min_twice = zone
        .pour_min_island_mm2()
        .map(|mm2| (mm2 * TWICE_NM2_PER_MM2).ceil() as i128);
    let dead = zone.remove_dead_islands && zone.net != 0;
    if min_twice.is_none() && !dead {
        return (pieces, Vec::new());
    }
    let anchors = if dead {
        NetCopper::of(board, zone, layers)
    } else {
        NetCopper::default()
    };
    pieces.into_iter().partition(|piece| {
        min_twice.is_none_or(|min| piece.twice_outer_area() >= min)
            && (!dead || anchors.touches(piece))
    })
}

/// The copper of a pour's net on its layer, other than pours: what keeps an
/// island of its fill alive.
#[derive(Default)]
struct NetCopper {
    shapes: Vec<Shape>,
    areas: Vec<Polygon>,
}

impl NetCopper {
    fn of(board: &PcbBoard, zone: &Zone, layers: u32) -> Self {
        let net = zone.net;
        let mut shapes = Vec::new();
        // As the obstacles read them: per-layer sizes (#2401), free pads
        // and copper arcs (#2373).
        let frame = free_pad_frame();
        let pads = board
            .footprints
            .iter()
            .flat_map(|fp| fp.pads.iter().map(move |pad| (fp, pad)))
            .chain(board.free.pads.iter().map(|pad| (&frame, pad)));
        for (footprint, pad) in pads {
            // A plated pad joins no pour where it has no land (#4518).
            if pad.net.as_ref().is_some_and(|n| n.number == net) {
                let pieces = pad_pieces(footprint, pad).unwrap_or_default();
                let landed = layers & !landless_layers(footprint, pad);
                shapes.extend(pieces_on(pieces, landed));
            }
        }
        let on_layer = |name: &str| layer_mask(std::iter::once(name)) & layers != 0;
        for segment in &board.segments {
            if segment.net == net && on_layer(&segment.layer) {
                shapes.extend(track_shape(segment).ok());
            }
        }
        for arc in &board.free.arcs {
            if arc.net == net && on_layer(&arc.layer) {
                shapes.extend(arc_shapes(arc).unwrap_or_default());
            }
        }
        for via in &board.vias {
            if via.net == net {
                shapes.extend(pieces_on(via_pieces(via).unwrap_or_default(), layers));
            }
        }
        let areas = board
            .zones
            .iter()
            .filter(|other| other.uuid != zone.uuid && !other.is_pour() && !other.is_rule_area())
            .filter(|other| other.net == net && on_layer(&other.layer))
            .filter_map(zone_area)
            .filter(|area| area.outer.len() >= 3)
            .collect();
        NetCopper { shapes, areas }
    }

    /// Whether any of it meets `piece`. Copper whose box misses the piece's
    /// box cannot, so the exact test runs only on the rest (#3946): every
    /// piece against every net copper was a large share of a fill.
    fn touches(&self, piece: &Polygon) -> bool {
        let Some(reach) = piece.bounds().map(|b| b.inflate(BOX_SLACK)) else {
            return self.shapes.iter().any(|s| shape_meets_area(s, piece))
                || self.areas.iter().any(|a| areas_meet(a, piece));
        };
        let near = |b: Option<RectNm>| b.is_none_or(|b| b.intersects(&reach));
        (self.shapes.iter())
            .filter(|s| near(Some(s.aabb())))
            .any(|s| shape_meets_area(s, piece))
            || (self.areas.iter())
                .filter(|a| near(a.bounds()))
                .any(|a| areas_meet(a, piece))
    }
}

#[cfg(test)]
#[path = "islands_tests.rs"]
mod tests;
