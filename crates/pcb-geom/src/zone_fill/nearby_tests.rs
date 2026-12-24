//! #4139: the copper made again near an edit is the copper of a fill in
//! full, and an ordinary edit does not fall back to one. That a refill as a
//! whole equals a full fill is `refill_tests` and the corpus test.

use signex_types::pcb::{PcbBoard, Point};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;

use super::*;
use crate::region::offset;
use crate::tool_fixture::{empty_board, pad_part, track, zone};
use crate::zone_fill::obstacles::{GrownFills, without_remnants};
use crate::zone_fill::{PourRun, board_area};

/// A 40 mm pour of net 1 with 64 pads in it, every fourth of its own net.
fn plane() -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.2,
        min_thickness: 0.2,
        thermal_relief: true,
        thermal_gap: 0.3,
        thermal_width: 0.3,
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 40.0, 40.0))
    });
    for n in 0..64_u32 {
        let at = (f64::from(n % 8) * 5.0 + 2.5, f64::from(n / 8) * 5.0 + 2.5);
        let net = if n % 4 == 0 { 1 } else { 3 };
        board
            .footprints
            .push(pad_part(100 + u128::from(n), at, 1.0, net));
    }
    board
}

fn cut(board: &PcbBoard) -> Cut {
    let run = PourRun {
        board,
        index: 0,
        zone: &board.zones[0],
        earlier: &[],
        grown: &GrownFills::default(),
    };
    run.cut().expect("a pour that fills")
}

/// The copper of the pour made near the change from `before` to `after`.
fn near(before: &PcbBoard, after: &PcbBoard) -> Option<Vec<Polygon>> {
    let inside = board_area(after);
    let (was, is, zone) = (cut(before), cut(after), &after.zones[0]);
    let full = was.copper(zone, inside.as_deref()).expect("copper");
    let copper: Vec<&Polygon> = full.iter().collect();
    copper_after(zone, &copper, &was, &is, inside.as_deref())
}

/// The edit is made near the change both ways, and gives the full fill.
fn both_ways(a: &PcbBoard, b: &PcbBoard) {
    for (before, after) in [(a, b), (b, a)] {
        let full = cut(after).copper(&after.zones[0], board_area(after).as_deref());
        assert_eq!(near(before, after).map(Ok), Some(full));
    }
}

#[test]
fn a_moved_part_is_filled_near_it() {
    let board = plane();
    // Part 9 is of another net, part 12 of the pour's own, with its spokes.
    for part in [9, 12] {
        let mut after = board.clone();
        after.footprints[part].position = Point::new(20.3, 19.7);
        both_ways(&board, &after);
    }
}

/// A track from edge to edge parts the pour, so its outer ring changes.
#[test]
fn a_track_that_parts_the_pour_is_filled_near_it() {
    let board = plane();
    let mut after = board.clone();
    after
        .segments
        .push(track(200, (-1.0, 20.1), (41.0, 20.1), 3));
    both_ways(&board, &after);
}

/// Growing this fill ring by ring is growing it whole. On other fills a
/// rounded corner can differ within its chord sag (`clearance_tests`).
#[test]
fn a_fill_grown_ring_by_ring_is_the_fill_grown_whole() {
    let board = plane();
    let fills = crate::zone_fills(&board);
    let pieces = &fills.of(0).expect("the plane").pieces;
    assert!(pieces.iter().any(|piece| piece.holes.len() > 10));
    let by = 150_183;
    let everywhere = RectNm::new(
        PointNm::new(-100_000_000, -100_000_000),
        PointNm::new(100_000_000, 100_000_000),
    );
    let grown = GrownFills::default();
    let by_ring = (pieces.iter())
        .flat_map(|piece| grown.piece(piece, by, &everywhere))
        .collect();
    let whole = without_remnants(offset(pieces, by));
    assert_eq!(ordered(by_ring), ordered(whole));
}

/// A second pour fills after the plane and keeps clear of its fill: a part
/// moved in the plane changes one ring of that fill, not all of it.
#[test]
fn a_part_moved_in_an_earlier_pour_is_filled_near_it() {
    let mut before = plane();
    before.zones[0].priority = 1;
    before.zones.push(Zone {
        clearance: 0.2,
        ..zone(2, 2, POUR_FILL, (-5.0, -5.0, 45.0, 45.0))
    });
    let mut after = before.clone();
    after.footprints[9].position = Point::new(20.3, 19.7);
    let grown = GrownFills::default();
    let [was, is] = [&before, &after].map(|board| {
        let fills = crate::zone_fills(board);
        let earlier = [fills.of(0).expect("the plane")];
        let run = PourRun {
            board,
            index: 1,
            zone: &board.zones[1],
            earlier: &earlier,
            grown: &grown,
        };
        run.cut().expect("a pour that fills")
    });
    let (zone, inside) = (&after.zones[1], board_area(&after));
    let full = was.copper(zone, inside.as_deref()).expect("copper");
    let copper: Vec<&Polygon> = full.iter().collect();
    let near = copper_after(zone, &copper, &was, &is, inside.as_deref());
    assert_eq!(near.map(Ok), Some(is.copper(zone, inside.as_deref())));
}

/// A cut in a slanted board edge depends on the others in it.
#[test]
fn a_part_moved_at_a_slanted_board_edge_is_left_to_a_full_fill() {
    let mut board = plane();
    let corners = [(0.0, 0.0), (40.0, 1.0), (40.0, 40.0), (0.0, 40.0)];
    board.outline = corners.map(|(x, y)| Point::new(x, y)).to_vec();
    let mut at_edge = board.clone();
    at_edge.footprints[3].position = Point::new(17.3, 1.0);
    assert!(near(&board, &at_edge).is_none());
    // Away from that edge the fill is made near the part.
    let mut inside = board.clone();
    inside.footprints[27].position = Point::new(17.9, 17.1);
    both_ways(&board, &inside);
}

/// A chamfer that ends just inside the box crosses neither diagonal of it.
#[test]
fn an_edge_is_seen_to_enter_a_box_whichever_way_it_runs() {
    let nm = |x: i64, y: i64| PointNm::new(x * 100_000, y * 100_000);
    let chamfer = (nm(0, 50), nm(50, 0));
    let rect = RectNm::new(nm(49, -2), nm(150, 20));
    assert!(passes(chamfer, &rect));
    assert!(passes((chamfer.1, chamfer.0), &rect));
    assert!(!passes(chamfer, &RectNm::new(nm(60, -2), nm(150, 20))));
}

#[test]
fn a_hatched_pour_is_left_to_a_full_fill() {
    let mut board = plane();
    board.zones[0].fill_mode = PourFillMode::Hatched;
    board.zones[0].hatch_width = 0.5;
    board.zones[0].hatch_gap = 1.5;
    let mut after = board.clone();
    after.footprints[9].position = Point::new(20.3, 19.7);
    assert!(near(&board, &after).is_none());
}
