//! The copper areas of a board's zones as the images draw them: a pour's
//! computed fill (#2216) and any other copper zone filled solid, the same
//! copper the canvas and the board PDF show.

use pcb_geom::{
    EdgeGaps, PointNm, Polygon, ZoneFills, zone_area, zone_fills_for_output_keeping_edges,
};
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::pcb_layer::PcbLayer;

use super::collect::used_copper;
use super::layers::CopperStack;
use super::{FabExtras, FailedZone, FilledRegion};

impl FabExtras {
    /// The extras of `board`: its zones' copper. Its text is written from
    /// the board itself (#2368), so `strokes` is empty.
    /// A pour whose fill could not be computed is listed in `failed_fills`
    /// (#4012) and a solid zone the geometry cannot hold in `failed_zones`
    /// (#4211); either refuses the copper outputs.
    pub fn of_board(board: &PcbBoard) -> Self {
        Self::of_board_keeping_edges(board, &EdgeGaps::none())
    }

    /// [`Self::of_board`] with each pour kept the board-edge clearance
    /// `gaps` gives it (#4299, `signex_drc::DrcRules::pour_edge_gaps`): the
    /// copper the design rule check measures.
    pub fn of_board_keeping_edges(board: &PcbBoard, gaps: &EdgeGaps) -> Self {
        let fills = zone_fills_for_output_keeping_edges(board, gaps);
        let mut extras = FabExtras {
            zone_fills: zone_regions(board, &fills),
            strokes: Vec::new(),
            failed_fills: fills.failed_fills(),
            failed_zones: board.zones.iter().filter_map(failed_zone).collect(),
        };
        // Numbered by the stack a set of these extras is built with (#4232);
        // a board with none skips the walk.
        if extras.failed_zones.is_empty() {
            return extras;
        }
        let stack = CopperStack::of(board, used_copper(board, &extras).into_iter());
        for failed in &mut extras.failed_zones {
            failed.number = stack.name_number(failed.copper);
        }
        extras
    }
}

/// `zone` when it is solid copper with no area [`zone_regions`] can draw;
/// [`FabExtras::of_board`] numbers its layer.
fn failed_zone(zone: &Zone) -> Option<FailedZone> {
    let copper = zone.pcb_layer()?.copper()?;
    if zone.is_rule_area() || zone.is_pour() || zone_area(zone).is_some() {
        return None;
    }
    Some(FailedZone {
        zone: zone.uuid,
        copper,
        number: 0,
    })
}

/// Every copper area of `board`'s zones, in board order: each piece of a
/// pour's fill from `fills`, and the outline less holes of every other
/// copper zone that is not a rule area or keepout.
fn zone_regions(board: &PcbBoard, fills: &ZoneFills) -> Vec<FilledRegion> {
    let mut regions = Vec::new();
    for (index, zone) in board.zones.iter().enumerate() {
        let Some(layer) = zone.pcb_layer().filter(|l| l.is_copper()) else {
            continue;
        };
        if zone.is_rule_area() {
            continue;
        }
        // A pour with no fill holds none on purpose (unfilled, counted in
        // the notes) or failed (`failed_fills`, which refuses the outputs).
        let pieces = if zone.is_pour() {
            fills
                .of(index)
                .map(|fill| fill.pieces.clone())
                .unwrap_or_default()
        } else {
            zone_area(zone).into_iter().collect()
        };
        let net_name = zone_net_name(board, zone);
        regions.extend(pieces.iter().map(|piece| region(layer, &net_name, piece)));
    }
    regions
}

fn region(layer: PcbLayer, net_name: &str, piece: &Polygon) -> FilledRegion {
    FilledRegion {
        layer,
        net_name: net_name.to_string(),
        outline: ring_mm(&piece.outer),
        holes: piece.holes.iter().map(|hole| ring_mm(hole)).collect(),
    }
}

fn ring_mm(ring: &[PointNm]) -> Vec<Point> {
    ring.iter().map(|p| p.to_mm()).collect()
}

/// The zone's net name, else the name the board gives its net number.
fn zone_net_name(board: &PcbBoard, zone: &Zone) -> String {
    if !zone.net_name.is_empty() || zone.net == 0 {
        return zone.net_name.clone();
    }
    board
        .nets
        .iter()
        .find(|n| n.number == zone.net)
        .map(|n| n.name.clone())
        .unwrap_or_default()
}
