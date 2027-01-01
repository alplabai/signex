use signex_types::pcb::SOLID_FILL;
use signex_types::zone_keepout::KEEPOUT_FILL;

use super::*;
use crate::tool_fixture::{MM, clearance, empty_board, pad_part, track, via, zone};

/// #2373: free pads and copper arcs are copper the stitching keeps clear
/// of, another net's by the clearance and a pad of its own net as a landing.
#[test]
fn stitching_keeps_off_free_pads_and_free_copper_arcs() {
    let mut board = board();
    let all = stitch_points(&board, &area(&board), spec(), clearance);
    assert_eq!(all.len(), 20);
    let free_pad = |n: u128, at: (f64, f64), net: u32| {
        let mut pad = pad_part(n, (0.0, 0.0), 1.0, net).pads.remove(0);
        pad.position = signex_types::pcb::Point::new(at.0, at.1);
        pad
    };
    // A SIG free pad on the grid point (-4, -4), a GND one on (4, 4).
    board.free.pads.push(free_pad(40, (-4.0, -4.0), 3));
    board.free.pads.push(free_pad(42, (4.0, 4.0), 1));
    // A SIG free arc through the grid point (0, 4).
    board.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: uuid::Uuid::from_u128(44),
        start: signex_types::pcb::Point::new(-1.0, 4.2),
        mid: signex_types::pcb::Point::new(0.0, 4.0),
        end: signex_types::pcb::Point::new(1.0, 4.2),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 3,
        locked: false,
        end_cap: Default::default(),
    });
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    for blocked in [(-4, -4), (4, 4), (0, 4)] {
        let at = PointNm::new(blocked.0 * MM, blocked.1 * MM);
        assert!(!points.contains(&at), "a via on the free copper at {at:?}");
    }
    assert_eq!(points.len(), 17, "{points:?}");
}
use crate::zone_fill::zone_area;

const DIAMETER: i64 = 600_000;

fn spec() -> StitchSpec {
    StitchSpec {
        net: 1,
        pitch: 2 * MM,
        diameter: DIAMETER,
    }
}

/// A net-1 region over (-5,-5)..(5,5) mm crossed at y = 0 by a net-2 track.
fn board() -> PcbBoard {
    let mut board = empty_board();
    board
        .zones
        .push(zone(10, 1, SOLID_FILL, (-5.0, -5.0, 5.0, 5.0)));
    board.segments.push(track(20, (-10.0, 0.0), (10.0, 0.0), 2));
    board
}

fn area(board: &PcbBoard) -> Vec<Polygon> {
    vec![zone_area(&board.zones[0]).expect("an area")]
}

/// #4349: the obstacle list (stitching, teardrops, glossing) reads a
/// keepout zone as the check does: a via may stand in its hole, never on
/// the keepout. A keepout over (-4,-4)..(4,4) mm with a hole over
/// (-2,-2)..(2,2) leaves the grid point at the origin. Before, the hole was
/// dropped and no via stood there.
#[test]
fn a_via_may_stand_in_a_keepout_zones_hole() {
    use signex_types::pcb::Point;

    let mut board = empty_board();
    board
        .zones
        .push(zone(10, 1, SOLID_FILL, (-5.0, -5.0, 5.0, 5.0)));
    let mut keepout = zone(11, 0, KEEPOUT_FILL, (-4.0, -4.0, 4.0, 4.0));
    keepout.holes = vec![vec![
        Point::new(-2.0, -2.0),
        Point::new(2.0, -2.0),
        Point::new(2.0, 2.0),
        Point::new(-2.0, 2.0),
    ]];
    board.zones.push(keepout);

    let points = stitch_points(&board, &area(&board), spec(), clearance);

    assert!(points.contains(&PointNm::new(0, 0)), "{points:?}");
    let in_hole = |p: &PointNm| p.x.abs() < 2 * MM && p.y.abs() < 2 * MM;
    let off_keepout = |p: &PointNm| p.x.abs() > 4 * MM || p.y.abs() > 4 * MM;
    for p in &points {
        assert!(in_hole(p) || off_keepout(p), "{p:?} on the keepout");
    }
}

#[test]
fn vias_fill_the_area_on_the_grid_clear_of_other_nets() {
    let board = board();
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    // x -4..4 and y -4, -2, 2, 4 in 2 mm steps: the y = 0 row is on the
    // net-2 track.
    assert_eq!(points.len(), 20, "{points:?}");
    let other = track_shape_of(&board);
    for p in &points {
        assert_eq!(p.x.rem_euclid(2 * MM), 0, "on the grid");
        assert!(p.x.abs() <= 4 * MM && p.y.abs() <= 4 * MM && p.y != 0);
        let disc = Shape::Disc {
            center: *p,
            radius: DIAMETER / 2,
        };
        assert!(!disc.separation(&other).is_under(clearance(1, 2)));
    }
    assert_eq!(points[0], PointNm::new(-4 * MM, -4 * MM), "rows top first");
}

fn track_shape_of(board: &PcbBoard) -> Shape {
    crate::index::track_shape(&board.segments[0]).expect("a track")
}

#[test]
fn stitching_again_adds_nothing() {
    let mut board = board();
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    for (i, p) in points.iter().enumerate() {
        let mm = p.to_mm();
        board.vias.push(via(100 + i as u128, (mm.x, mm.y), 0.6, 1));
    }
    assert!(stitch_points(&board, &area(&board), spec(), clearance).is_empty());
}

#[test]
fn a_keepout_and_the_board_edge_keep_vias_out() {
    let mut board = board();
    board
        .zones
        .push(zone(11, 0, KEEPOUT_FILL, (0.0, 0.0, 5.0, 5.0)));
    board.outline = vec![
        signex_types::pcb::Point::new(-5.0, -5.0),
        signex_types::pcb::Point::new(3.0, -5.0),
        signex_types::pcb::Point::new(3.0, 5.0),
        signex_types::pcb::Point::new(-5.0, 5.0),
    ];
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    assert!(!points.is_empty());
    for p in &points {
        assert!(
            !(p.x >= -DIAMETER && p.y >= -DIAMETER),
            "{p:?} in the keepout"
        );
        assert!(p.x <= 2 * MM, "{p:?} past the board edge");
    }
}

/// #4355: a keepout that forbids only tracks lets stitching vias stand in
/// it; the same square as an all-copper keepout keeps them out (above).
#[test]
fn a_tracks_only_keepout_lets_stitching_vias_in() {
    let mut board = board();
    let mut tracks_only = zone(11, 0, KEEPOUT_FILL, (0.0, 0.0, 5.0, 5.0));
    tracks_only.keepout_forbids = Some(signex_types::sketch::attr::KeepoutKinds {
        no_routing: true,
        ..Default::default()
    });
    board.zones.push(tracks_only);
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    let inside =
        |p: &&PointNm| p.x >= DIAMETER && p.y >= DIAMETER && p.x <= 4 * MM && p.y <= 4 * MM;
    assert!(points.iter().any(|p| inside(&p)), "{points:?}");
}

#[test]
fn a_pitch_under_the_via_size_or_no_net_places_nothing() {
    let board = board();
    let tight = StitchSpec {
        pitch: DIAMETER - 1,
        ..spec()
    };
    assert!(stitch_points(&board, &area(&board), tight, clearance).is_empty());
    let no_net = StitchSpec { net: 0, ..spec() };
    assert!(stitch_points(&board, &area(&board), no_net, clearance).is_empty());
}

#[test]
fn a_fill_of_another_net_on_another_layer_keeps_vias_out_but_a_pour_does_not() {
    let mut board = board();
    let mut pour = zone(
        13,
        3,
        signex_types::zone_pour::POUR_FILL,
        (0.0, 0.0, 5.0, 5.0),
    );
    pour.layer = "BottomCopper".into();
    board.zones.push(pour);
    let with_pour = stitch_points(&board, &area(&board), spec(), clearance);
    assert_eq!(with_pour.len(), 20, "a pour clears around new vias");

    let mut fill = zone(12, 3, SOLID_FILL, (0.0, 0.0, 5.0, 5.0));
    fill.layer = "BottomCopper".into();
    board.zones.push(fill);
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    assert!(!points.is_empty());
    assert!(points.len() < 20);
    for p in &points {
        assert!(
            !(p.x >= -DIAMETER && p.y >= -DIAMETER),
            "{p:?} through the other net's fill"
        );
    }
}

#[test]
fn board_sketch_cutouts_and_mounting_holes_keep_vias_out() {
    use signex_types::pcb::Point;
    use signex_types::pcb_sketch::{BoardSketch, PcbCutout, PcbHole};
    let mut board = board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![PcbCutout {
            uuid: uuid::Uuid::from_u128(30),
            boundary: vec![
                Point::new(1.0, 1.0),
                Point::new(5.0, 1.0),
                Point::new(5.0, 5.0),
                Point::new(1.0, 5.0),
            ],
            edge_radius: 0.0,
            through: true,
            depth: None,
            side: Default::default(),
        }],
        holes: vec![PcbHole {
            uuid: uuid::Uuid::from_u128(31),
            position: Point::new(-4.0, -4.0),
            drill: 1.0,
            plated: false,
            net: None,
            unknown_columns: Default::default(),
        }],
        ..BoardSketch::default()
    });
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    assert!(!points.is_empty());
    assert!(
        !points.contains(&PointNm::new(-4 * MM, -4 * MM)),
        "on the hole"
    );
    for p in &points {
        assert!(
            !(p.x >= MM - DIAMETER && p.y >= MM - DIAMETER),
            "{p:?} in or by the cutout"
        );
    }
}

/// #3206: a via passes through a pocket's floor, so stitching keeps vias
/// out of every pocket, however shallow, while the pour fills the layers the
/// pocket does not reach.
#[test]
fn a_shallow_pocket_keeps_vias_out() {
    use signex_types::pcb::Point;
    use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
    use signex_types::sketch::attr::PocketSide;
    let mut board = board();
    let before = stitch_points(&board, &area(&board), spec(), clearance);
    assert!(before.contains(&PointNm::new(2 * MM, 2 * MM)));
    board.sketch = Some(BoardSketch {
        cutouts: vec![PcbCutout {
            uuid: uuid::Uuid::from_u128(30),
            boundary: vec![
                Point::new(1.0, 1.0),
                Point::new(5.0, 1.0),
                Point::new(5.0, 5.0),
                Point::new(1.0, 5.0),
            ],
            edge_radius: 0.0,
            through: false,
            depth: Some(0.1),
            side: PocketSide::Bottom,
        }],
        ..BoardSketch::default()
    });
    let points = stitch_points(&board, &area(&board), spec(), clearance);
    assert!(!points.is_empty());
    for p in &points {
        assert!(
            !(p.x >= MM - DIAMETER && p.y >= MM - DIAMETER),
            "{p:?} in or by the pocket"
        );
    }
}
