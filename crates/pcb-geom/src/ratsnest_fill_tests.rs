//! #2216: the ratsnest joins copper through a pour's fill, not its outline.
//! The board is `two_pads_with`'s: net-1 pads at (0,0) and (20,0).

use super::*;
use signex_types::zone_pour::POUR_FILL;

/// A net-1 pour over both pads, clearance `clearance` mm.
fn pour(clearance: f64) -> signex_types::pcb::Zone {
    let mut z = zone(1, "TopCopper", (-5.0, -5.0, 25.0, 5.0));
    z.fill_type = POUR_FILL.into();
    z.clearance = clearance;
    z
}

fn square_hole(cx: f64, cy: f64, half: f64) -> Vec<Point> {
    vec![
        Point::new(cx - half, cy - half),
        Point::new(cx + half, cy - half),
        Point::new(cx + half, cy + half),
        Point::new(cx - half, cy + half),
    ]
}

#[test]
fn pads_on_the_fill_get_no_ratsnest_line() {
    assert!(ratsnest(&two_pads_with(Vec::new(), Vec::new(), vec![pour(0.2)])).is_empty());
}

#[test]
fn a_pad_in_a_pour_hole_gets_a_ratsnest_line() {
    let mut z = pour(0.2);
    z.holes = vec![square_hole(20.0, 0.0, 2.0)];
    assert_eq!(
        ratsnest(&two_pads_with(Vec::new(), Vec::new(), vec![z])),
        apart()
    );
}

#[test]
fn a_pad_in_a_solid_zones_hole_gets_a_ratsnest_line_too() {
    let mut z = zone(1, "TopCopper", (-5.0, -5.0, 25.0, 5.0));
    z.holes = vec![square_hole(20.0, 0.0, 2.0)];
    assert_eq!(
        ratsnest(&two_pads_with(Vec::new(), Vec::new(), vec![z])),
        apart()
    );
}

#[test]
fn a_pad_inside_the_clearance_band_gets_a_ratsnest_line() {
    // A net-2 track 0.575 mm above pad 2's edge: with a 2 mm clearance the
    // fill keeps clear of the whole pad, with 0.2 mm it reaches it.
    let other = track(9, (18.0, 1.2), (22.0, 1.2), 2, "TopCopper");
    let wide = two_pads_with(vec![other.clone()], Vec::new(), vec![pour(2.0)]);
    assert_eq!(ratsnest(&wide), apart());
    let narrow = two_pads_with(vec![other], Vec::new(), vec![pour(0.2)]);
    assert!(ratsnest(&narrow).is_empty());
}

#[test]
fn pads_on_two_pieces_of_one_pour_get_a_ratsnest_line() {
    let wall = track(9, (10.0, -6.0), (10.0, 6.0), 2, "TopCopper");
    let lines = ratsnest(&two_pads_with(vec![wall], Vec::new(), vec![pour(0.2)]));
    assert_eq!(lines, apart());
}

#[test]
fn the_fills_passed_in_are_the_ones_used() {
    let board = two_pads_with(Vec::new(), Vec::new(), vec![pour(0.2)]);
    assert!(ratsnest_with_fills(&board, &zone_fills(&board)).is_empty());
    assert_eq!(ratsnest_with_fills(&board, &ZoneFills::default()), apart());
}

/// A track joins the two pads. With the board's own index the copper is one
/// island; with the index of the board stripped of its copper no touch is
/// found, so the pads stay apart: the index passed in is the one queried.
#[test]
fn the_copper_and_index_passed_in_are_the_ones_used() {
    let joined = track(9, (0.0, 0.0), (20.0, 0.0), 1, "TopCopper");
    let board = two_pads_with(vec![joined], Vec::new(), Vec::new());
    let fills = ZoneFills::default();
    let copper = collect_copper(&board);
    let index = PieceIndex::new(&copper);
    assert!(ratsnest_with_copper(&board, &fills, &copper, &index, &OneWorker).is_empty());

    let mut bare = board.clone();
    bare.footprints.clear();
    bare.segments.clear();
    let other_index = PieceIndex::new(&collect_copper(&bare));
    assert_eq!(
        ratsnest_with_copper(&board, &fills, &copper, &other_index, &OneWorker),
        apart()
    );
    assert!(ratsnest_with_copper(&board, &fills, &[], &index, &OneWorker).is_empty());
}

/// A track that reaches only a via's wider inner ring is joined to it: the
/// via is found by its ring on that layer, not by its size on top (#4139).
#[test]
fn a_track_on_a_vias_wider_inner_ring_is_joined_to_it() {
    let mut board = two_pads_with(
        vec![
            track(1, (0.0, 0.0), (3.0, 0.0), 1, "TopCopper"),
            track(2, (3.5, 0.0), (20.0, 0.0), 1, "Inner1Copper"),
        ],
        vec![via(1, (3.0, 0.0), 1)],
        Vec::new(),
    );
    board.vias[0].layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
        top: 0.6,
        middle: 1.2,
        bottom: 0.6,
    });
    board.footprints[0].pads[1].layers = vec!["Inner1Copper".into()];
    assert!(ratsnest(&board).is_empty());

    board.vias[0].layer_sizes = None;
    assert_eq!(ratsnest(&board).len(), 1);
}

/// Workers whose last job ends first.
struct LastFirst;

impl Workers for LastFirst {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        (0..count).rev().for_each(job);
    }
}

/// 100 short tracks on a pour cut in two by a wall: more pairs than one job
/// takes, and the pads on either side of the wall stay apart.
#[test]
fn copper_measured_in_groups_gives_the_same_ratsnest() {
    let wall = track(9, (10.0, -6.0), (10.0, 6.0), 2, "TopCopper");
    let spots = (0u32..100).map(|n| {
        let x = f64::from(n % 25) - 3.0;
        let y = f64::from(n / 25) * 1.2 - 3.0;
        track(100 + u128::from(n), (x, y), (x + 0.1, y), 1, "TopCopper")
    });
    let tracks = std::iter::once(wall).chain(spots).collect();
    let board = two_pads_with(tracks, Vec::new(), vec![pour(0.2)]);
    let (fills, copper) = (zone_fills(&board), collect_copper(&board));
    let index = PieceIndex::new(&copper);
    let one = ratsnest_with_copper(&board, &fills, &copper, &index, &OneWorker);
    assert!(!one.is_empty());
    let grouped = ratsnest_with_copper(&board, &fills, &copper, &index, &LastFirst);
    assert_eq!(grouped, one);
}
