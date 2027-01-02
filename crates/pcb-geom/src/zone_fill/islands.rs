//! Island removal of a pour's fill (#2216): the pieces below the pour's
//! minimum island area, measured inside each piece's outline with its holes
//! not subtracted (#4322), and with `remove_dead_islands` the pieces that touch
//! no copper of the pour's net (dead copper). A pour with no net keeps its
//! islands under the second rule: no copper is "its net".

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_free::free_pad_frame;

use super::relief::{Reliefs, joined, overlap};
use super::zone_area;
use crate::area_touch::{areas_meet, shape_meets_area};
use crate::bare_hole::landless_layers;
use crate::copper::{layer_mask, pad_pieces, pieces_on, via_pieces};
use crate::free::arc_shapes;
use crate::index::track_shape;
use crate::rect::RectNm;
use crate::region::{Polygon, difference, intersection};
use crate::shape::Shape;

/// Twice an area of one mm², in nm².
const TWICE_NM2_PER_MM2: f64 = 2.0e12;

/// Room for a box rounded to whole nm, so the box test before the exact
/// one never leaves out copper that touches.
const BOX_SLACK: i64 = 2;

/// What `zone`'s island rules leave of its copper.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub pieces: Vec<Polygon>,
    pub islands: Vec<Polygon>,
    /// The copper as it came, when a piece was trimmed; else empty
    /// ([`super::ZoneFill::joined`]).
    pub joined: Vec<Polygon>,
}

/// `copper`, the pour's pieces with its thermal spokes joined, less the
/// islands `zone`'s rules drop (#4558). The area rule measures each piece
/// as it was before `reliefs`' spokes joined it, so a spoke never makes an
/// island big enough to stay, and a small piece a spoke joined to a larger
/// one goes with that spoke. The dead-copper rule reads the joined copper,
/// so a spoke to a pad of the net still keeps an island.
pub(super) fn drop_islands(
    board: &PcbBoard,
    zone: &Zone,
    layers: u32,
    copper: Vec<Polygon>,
    reliefs: &Reliefs,
) -> Kept {
    let min_twice = zone
        .pour_min_island_mm2()
        .map(|mm2| (mm2 * TWICE_NM2_PER_MM2).ceil() as i128);
    let dead = zone.remove_dead_islands && zone.net != 0;
    if min_twice.is_none() && !dead {
        return Kept {
            pieces: copper,
            ..Kept::default()
        };
    }
    let anchors = if dead {
        NetCopper::of(board, zone, layers)
    } else {
        NetCopper::default()
    };
    let mut kept = Kept::default();
    let mut is_trimmed = false;
    for piece in &copper {
        let measured = min_twice.map_or(Measured::Whole(true), |min| measure(piece, reliefs, min));
        let pieces = match measured {
            Measured::Whole(false) => {
                kept.islands.push(piece.clone());
                continue;
            }
            Measured::Whole(true) => vec![piece.clone()],
            Measured::Trimmed { pieces, small } => {
                is_trimmed = true;
                kept.islands.extend(small);
                pieces
            }
        };
        for piece in pieces {
            if !dead || anchors.touches(&piece) {
                kept.pieces.push(piece);
            } else {
                kept.islands.push(piece);
            }
        }
    }
    if is_trimmed {
        kept.joined = copper;
    }
    kept
}

/// What the area rule makes of one joined piece.
enum Measured {
    /// The piece stays whole (`true`) or goes whole.
    Whole(bool),
    /// Small pieces a spoke joined go: what is left, and those.
    Trimmed {
        pieces: Vec<Polygon>,
        small: Vec<Polygon>,
    },
}

/// The area rule on `piece`, twice `min` nm2 the least area. Its pieces
/// before the spokes joined are what is left outside the relief gaps: a
/// spoke reaches a spoke width past its gap into copper, so outside the
/// gaps it lies over that copper, and a part that is spoke only is left
/// out.
fn measure(piece: &Polygon, reliefs: &Reliefs, min: i128) -> Measured {
    if piece.twice_outer_area() < min {
        return Measured::Whole(false);
    }
    let reach = piece.bounds();
    let near = |other: &&Polygon| match (reach, other.bounds()) {
        (Some(reach), Some(bounds)) => reach.intersects(&bounds),
        _ => true,
    };
    let gaps: Vec<Polygon> = reliefs.clear.iter().filter(near).cloned().collect();
    if gaps.is_empty() {
        return Measured::Whole(true);
    }
    let spokes: Vec<Polygon> = reliefs.spokes.iter().filter(near).cloned().collect();
    let (big, small): (Vec<Polygon>, Vec<Polygon>) =
        (difference(std::slice::from_ref(piece), &gaps).into_iter())
            .partition(|part| part.twice_outer_area() >= min);
    let small: Vec<Polygon> = (small.into_iter())
        .filter(|part| !difference(std::slice::from_ref(part), &spokes).is_empty())
        .collect();
    match (big.is_empty(), small.is_empty()) {
        (true, _) => Measured::Whole(false),
        (false, true) => Measured::Whole(true),
        (false, false) => {
            let to_kept = |spoke: &&Polygon| !small.iter().any(|part| overlap(spoke, part));
            let spokes: Vec<Polygon> = spokes.iter().filter(to_kept).cloned().collect();
            let spokes = intersection(&spokes, std::slice::from_ref(piece));
            Measured::Trimmed {
                pieces: joined(big, &spokes),
                small,
            }
        }
    }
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
