//! #2460: the status bar's Routed and Unrouted counts.

use super::*;
use signex_types::pcb::{Footprint, Pad, PadNet, PadShape, PadType, Point, Segment, Zone};
use signex_types::zone_pour::POUR_FILL;

fn pad(n: u128, x: f64, net: u32) -> Pad {
    Pad {
        uuid: Uuid::from_u128(n),
        number: n.to_string(),
        pad_type: PadType::Smd,
        shape: PadShape::Rect,
        position: Point::new(x, 0.0),
        size: Point::new(1.0, 1.0),
        drill: None,
        layers: vec!["TopCopper".into()],
        net: Some(PadNet {
            number: net,
            name: format!("N{net}"),
        }),
        roundrect_ratio: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        layer_sizes: None,
        removed_rings: Vec::new(),
        net_locked: false,
        thermal: Default::default(),
        mask: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn part(reference: &str, n: u128, pads: Vec<Pad>) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(1000 + n),
        reference: reference.into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        cutouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        pads,
        graphics: Vec::new(),
        properties: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn track(n: u128, from: f64, to: f64, net: u32) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(2000 + n),
        start: Point::new(from, 0.0),
        end: Point::new(to, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
    }
}

/// A net-1 pour from x = -5 to 25 on the top copper.
fn pour() -> Zone {
    Zone {
        uuid: Uuid::from_u128(4000),
        net: 1,
        net_name: "N1".into(),
        layer: "TopCopper".into(),
        outline: vec![
            Point::new(-5.0, -5.0),
            Point::new(25.0, -5.0),
            Point::new(25.0, 5.0),
            Point::new(-5.0, 5.0),
        ],
        holes: Vec::new(),
        priority: 0,
        fill_type: POUR_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.2,
        min_thickness: 0.0,
        min_island_area: 0.0,
        remove_dead_islands: false,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        unknown: Default::default(),
        locked: false,
    }
}

fn board(footprints: Vec<Footprint>, segments: Vec<Segment>, zones: Vec<Zone>) -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints,
        segments,
        vias: Vec::new(),
        zones,
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn counts(board: &PcbBoard) -> ConnectionCounts {
    let fills = crate::zone_fills(board);
    connection_counts(board, &fills, &crate::ratsnest_with_fills(board, &fills))
}

fn name(designator: &str, pad: &str) -> PadName {
    PadName {
        designator: designator.into(),
        pad: pad.into(),
    }
}

/// C1-1 at x = 0, U1-2 at 10 and J1-3 at 20, all net 1.
fn three_pads() -> Vec<Footprint> {
    vec![
        part("C1", 1, vec![pad(1, 0.0, 1)]),
        part("U1", 2, vec![pad(2, 10.0, 1)]),
        part("J1", 3, vec![pad(3, 20.0, 1)]),
    ]
}

#[test]
fn an_empty_board_needs_no_connection() {
    assert_eq!(
        counts(&board(Vec::new(), Vec::new(), Vec::new())),
        ConnectionCounts::default()
    );
    let lone = vec![part("R1", 1, vec![pad(1, 0.0, 1)])];
    let c = counts(&board(lone, Vec::new(), Vec::new()));
    assert_eq!((c.total, c.unrouted, c.routed()), (0, 0, 0));
}

/// #4118: `route_net` answers the connections of its one net.
#[test]
fn each_net_counts_its_own_connections() {
    let mut parts = three_pads();
    parts.push(part("R1", 4, vec![pad(4, 40.0, 2)]));
    parts.push(part("R2", 5, vec![pad(5, 50.0, 2)]));
    let c = counts(&board(parts, vec![track(1, 0.0, 10.0, 1)], Vec::new()));
    assert_eq!(c.of_net(1), (2, 1));
    assert_eq!(c.of_net(2), (1, 1));
    assert_eq!(c.of_net(7), (0, 0));
    assert_eq!(c.net_totals.values().sum::<usize>(), c.total);
}

#[test]
fn a_fully_routed_net_counts_as_routed() {
    let tracks = vec![track(1, 0.0, 10.0, 1), track(2, 10.0, 20.0, 1)];
    let c = counts(&board(three_pads(), tracks, Vec::new()));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 0, 2));
    assert!(c.per_net.is_empty());
}

#[test]
fn a_partly_routed_net_names_the_pads_still_to_join() {
    let c = counts(&board(
        three_pads(),
        vec![track(1, 0.0, 10.0, 1)],
        Vec::new(),
    ));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 1, 1));
    let net = &c.per_net[&1];
    assert_eq!(net.lines.len(), 1);
    assert_eq!(net.pads, vec![(name("U1", "2"), name("J1", "3"))]);
    assert!(!net.pour_will_connect);
}

#[test]
fn nothing_routed_needs_one_less_than_the_pads() {
    let c = counts(&board(three_pads(), Vec::new(), Vec::new()));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 2, 0));
}

/// Two pads whose copper overlaps are one island: they need no connection.
#[test]
fn overlapping_pads_need_no_connection() {
    let both = vec![part("U1", 1, vec![pad(1, 0.0, 1), pad(2, 0.5, 1)])];
    let c = counts(&board(both, Vec::new(), Vec::new()));
    assert_eq!((c.total, c.unrouted), (0, 0));
}

#[test]
fn a_pour_over_the_pads_routes_them() {
    let c = counts(&board(three_pads(), Vec::new(), vec![pour()]));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 0, 2));
}

/// A pad the pour does not reach yet is unrouted, with the note that a
/// same-net pour will make the connection.
#[test]
fn a_pad_outside_the_pour_is_unrouted_and_the_pour_will_connect_it() {
    let mut zone = pour();
    zone.holes = vec![vec![
        Point::new(18.0, -2.0),
        Point::new(22.0, -2.0),
        Point::new(22.0, 2.0),
        Point::new(18.0, 2.0),
    ]];
    let c = counts(&board(three_pads(), Vec::new(), vec![zone]));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 1, 1));
    let net = &c.per_net[&1];
    assert!(net.pour_will_connect);
    assert!(net.failed_pours.is_empty());
    assert_eq!(net.pads, vec![(name("U1", "2"), name("J1", "3"))]);
}

/// #2750: a shelved pour holds no copper, so the Unrouted popover does not
/// say it will connect the pad.
#[test]
fn a_shelved_pour_will_not_connect_a_pad_outside_it() {
    let mut zone = pour();
    zone.shelved = true;
    zone.holes = vec![vec![
        Point::new(18.0, -2.0),
        Point::new(22.0, -2.0),
        Point::new(22.0, 2.0),
        Point::new(18.0, 2.0),
    ]];
    let c = counts(&board(three_pads(), Vec::new(), vec![zone]));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 2, 0));
    assert!(!c.per_net[&1].pour_will_connect);
    assert!(c.per_net[&1].failed_pours.is_empty(), "shelved, not failed");
}

/// The pour of the tests above hatched finer than the fill draws: its fill
/// fails with `Unfilled::Hatch` (#4012).
fn too_fine(zone: Zone) -> Zone {
    Zone {
        fill_mode: signex_types::zone_pour_shape::PourFillMode::Hatched,
        hatch_width: 0.000_001,
        hatch_gap: 0.000_001,
        ..zone
    }
}

/// PR #4148 review: a same-net pour whose fill failed holds no copper, so
/// it predicts no connection; the net names it with its reason instead.
#[test]
fn a_pour_whose_fill_failed_will_not_connect_and_is_named() {
    let c = counts(&board(three_pads(), Vec::new(), vec![too_fine(pour())]));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 2, 0));
    let net = &c.per_net[&1];
    assert!(!net.pour_will_connect, "a failed fill connects nothing");
    let failed = crate::FailedFill {
        zone: Uuid::from_u128(4000),
        why: crate::Unfilled::Hatch,
    };
    assert_eq!(net.failed_pours, vec![failed]);
}

/// PR #4148 review: a failed fill on a net with no unrouted line, here
/// fully routed by tracks, is still named for its net, so the coverage
/// reads incomplete. A pour with no net joins no pads and is not named.
#[test]
fn a_failed_pour_of_a_routed_net_is_still_named() {
    let tracks = vec![track(1, 0.0, 10.0, 1), track(2, 10.0, 20.0, 1)];
    let no_net = Zone {
        uuid: Uuid::from_u128(4002),
        net: 0,
        ..too_fine(pour())
    };
    let zones = vec![too_fine(pour()), no_net];
    let c = counts(&board(three_pads(), tracks, zones));
    assert_eq!((c.total, c.unrouted, c.routed()), (2, 0, 2));
    assert!(c.per_net.is_empty());
    let failed = crate::FailedFill {
        zone: Uuid::from_u128(4000),
        why: crate::Unfilled::Hatch,
    };
    assert_eq!(c.failed_pours, BTreeMap::from([(1, vec![failed])]));
}

/// A pour that fills still predicts its connection beside a same-net pour
/// whose fill failed, and the failed one is still named.
#[test]
fn a_filled_pour_still_connects_beside_a_failed_one() {
    let mut filled = pour();
    filled.holes = vec![vec![
        Point::new(18.0, -2.0),
        Point::new(22.0, -2.0),
        Point::new(22.0, 2.0),
        Point::new(18.0, 2.0),
    ]];
    let failed = Zone {
        uuid: Uuid::from_u128(4001),
        ..too_fine(pour())
    };
    let c = counts(&board(three_pads(), Vec::new(), vec![filled, failed]));
    assert_eq!((c.total, c.unrouted), (2, 1));
    let net = &c.per_net[&1];
    assert!(net.pour_will_connect);
    assert_eq!(net.failed_pours.len(), 1);
    assert_eq!(net.failed_pours[0].zone, Uuid::from_u128(4001));
}

/// #3499: a pad is every piece of its copper. A through pad 1 mm on top
/// and 2 mm on the bottom (its first piece is the top one) meets a
/// same-net bottom pad only on the bottom: one island, as the ratsnest
/// draws it, so no connection is counted.
#[test]
fn a_pad_joins_through_any_of_its_per_layer_pieces() {
    use signex_types::pcb::LayerSizes;
    let mut through = pad(1, 0.0, 1);
    through.pad_type = PadType::Thru;
    through.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.0, 1.0),
        middle: Point::new(1.0, 1.0),
        bottom: Point::new(2.0, 2.0),
    });
    let mut below = pad(2, 1.3, 1);
    below.layers = vec!["BottomCopper".into()];
    let b = board(
        vec![part("J1", 1, vec![through]), part("R1", 2, vec![below])],
        Vec::new(),
        Vec::new(),
    );
    assert!(crate::ratsnest(&b).is_empty(), "the ratsnest joins them");
    let c = counts(&b);
    assert_eq!((c.total, c.unrouted), (0, 0));
}

/// #4118: `route_net` takes a net's lines the shortest first, lines of one
/// length in ratsnest order, each with the pads it joins.
#[test]
fn a_nets_lines_come_shortest_first_with_their_pads() {
    let line = |x: i64, length: i64| RatLine {
        net: 1,
        from: PointNm::new(x, 0),
        to: PointNm::new(x + length, 0),
    };
    let name = |pad: &str| PadName {
        designator: "U1".into(),
        pad: pad.into(),
    };
    let unrouted = NetUnrouted {
        lines: vec![line(0, 9), line(100, 2), line(200, 5), line(300, 2)],
        pads: vec![
            (name("1"), name("2")),
            (name("3"), name("4")),
            (name("5"), name("6")),
            (name("7"), name("8")),
        ],
        ..NetUnrouted::default()
    };
    let order: Vec<(i64, String)> = (unrouted.shortest_first().into_iter())
        .map(|(line, (from, _))| (line.from.x, from.pad))
        .collect();
    assert_eq!(
        order,
        [
            (100, "3".to_string()),
            (300, "7".to_string()),
            (200, "5".to_string()),
            (0, "1".to_string()),
        ]
    );
}

#[test]
fn routed_never_exceeds_total() {
    let c = ConnectionCounts {
        total: 1,
        unrouted: 3,
        per_net: BTreeMap::new(),
        failed_pours: BTreeMap::new(),
        net_totals: BTreeMap::new(),
    };
    assert_eq!(c.routed(), 0);
}
