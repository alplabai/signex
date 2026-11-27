//! #3181: one route for the canvas and the exports, around the blocks a
//! connection does not end on, its label where no block covers it.

use uuid::Uuid;

use super::*;
use crate::object_id::SequentialIds;

fn at(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn edge(block: Uuid) -> Endpoint {
    Endpoint { block, port: None }
}

/// Four 40 x 25 mm blocks in a row, 20 mm apart, as mockup row 171 lays
/// out Power In, Regulator, MCU and Load.
fn row_of_four(ids: &mut SequentialIds) -> (BlockDiagram, [Uuid; 4]) {
    let mut d = BlockDiagram::new();
    let mut blocks = [Uuid::nil(); 4];
    for (i, name) in ["Power In", "Regulator", "MCU", "Load"].iter().enumerate() {
        let x = 60.0 * i as f64;
        blocks[i] = d
            .add_block(ids, BlockFields::named(name, at(x, 0.0)))
            .unwrap();
    }
    (d, blocks)
}

/// Whether the segment `a`-`b` passes through the inside of `block`.
fn passes_through(a: Point, b: Point, block: &Block) -> bool {
    let f = block.bounds();
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x1 > f.x + 1e-6 && x0 < f.x + f.width - 1e-6 && y1 > f.y + 1e-6 && y0 < f.y + f.height - 1e-6
}

fn right_angles(route: &[Point]) -> bool {
    route
        .windows(2)
        .all(|w| (w[0].x - w[1].x).abs() < 1e-9 || (w[0].y - w[1].y).abs() < 1e-9)
}

#[test]
fn a_connection_past_a_block_goes_around_it_and_its_label_shows() {
    let mut ids = SequentialIds::default();
    let (mut d, [_, regulator, mcu, load]) = row_of_four(&mut ids);
    let c = d
        .connect(
            &mut ids,
            edge(regulator),
            edge(load),
            Interface::Power,
            "+3V3",
        )
        .unwrap();
    let link = d.connection(c).unwrap().clone();
    let route = d.route(&link).unwrap();
    assert!(right_angles(&route), "{route:?}");
    assert_eq!(
        route.first(),
        Some(&at(100.0, 12.5)),
        "Regulator's right side"
    );
    assert_eq!(route.last(), Some(&at(180.0, 12.5)), "Load's left side");
    let between = d.block(mcu).unwrap();
    for w in route.windows(2) {
        assert!(
            !passes_through(w[0], w[1], between),
            "crosses MCU: {route:?}"
        );
    }
    // The detour keeps a clearance off MCU.
    let f = between.bounds().grown(ROUTE_CLEARANCE_MM / 2.0);
    for w in route.windows(2) {
        let inside =
            |p: Point| f.x < p.x && p.x < f.x + f.width && f.y < p.y && p.y < f.y + f.height;
        assert!(!inside(w[0]) && !inside(w[1]), "{route:?}");
    }
    let label = d.label_point(&link).unwrap();
    assert!(
        d.blocks.iter().all(|b| !b.bounds().contains(label)),
        "the label {label:?} is under a block"
    );
    assert_eq!(
        d.connection_at(label, 0.5),
        Some(c),
        "the label is on the route"
    );
}

#[test]
fn a_connection_with_nothing_in_the_way_keeps_the_plain_route() {
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let c = d
        .connect(
            &mut ids,
            edge(power_in),
            edge(regulator),
            Interface::Power,
            "+5V",
        )
        .unwrap();
    let route = d.route(d.connection(c).unwrap()).unwrap();
    assert_eq!(
        route,
        [
            at(40.0, 12.5),
            at(50.0, 12.5),
            at(50.0, 12.5),
            at(60.0, 12.5)
        ]
    );
}

#[test]
fn a_straight_connection_carries_its_label_at_its_middle() {
    // A straight run is one segment, not two level halves: the label sits
    // halfway along it, from the canvas's route and from the export's
    // (the same route with its repeated point dropped).
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let c = d
        .connect(
            &mut ids,
            edge(power_in),
            edge(regulator),
            Interface::Power,
            "+5V",
        )
        .unwrap();
    let link = d.connection(c).unwrap().clone();
    assert_eq!(d.label_point(&link), Some(at(50.0, 12.5)));
    let route = d.route(&link).unwrap();
    let without_repeats = [route[0], route[1], route[3]];
    assert_eq!(d.route_label_point(&without_repeats), at(50.0, 12.5));
}

#[test]
fn the_routes_read_once_match_each_route() {
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, _, load]) = row_of_four(&mut ids);
    let ends = [(power_in, regulator), (regulator, load), (power_in, load)];
    let mut links = Vec::new();
    for (a, b) in ends {
        let link = d.connect(&mut ids, edge(a), edge(b), Interface::Signal, "");
        links.push(link.unwrap());
    }
    let routes = d.routes();
    for id in links {
        let link = d.connection(id).unwrap();
        let routed = routes.get(id).expect("routed");
        assert_eq!(Some(&routed.points), d.route(link).as_ref());
        assert_eq!(Some(routed.label), d.label_point(link));
        assert_eq!(
            routes.connection_at(routed.label, 0.5),
            d.connection_at(routed.label, 0.5)
        );
    }
}

#[test]
fn ends_on_crossing_axes_meet_in_one_turn() {
    let mut ids = SequentialIds::default();
    let mut d = BlockDiagram::new();
    let a = d
        .add_block(&mut ids, BlockFields::named("A", at(0.0, 0.0)))
        .unwrap();
    let b = d
        .add_block(&mut ids, BlockFields::named("B", at(100.0, 100.0)))
        .unwrap();
    let out = d
        .add_port(
            &mut ids,
            a,
            "OUT",
            PortSide::Right,
            10.0,
            PortDirection::Output,
        )
        .unwrap();
    let inp = d
        .add_port(&mut ids, b, "IN", PortSide::Top, 20.0, PortDirection::Input)
        .unwrap();
    let ends = (
        Endpoint {
            block: a,
            port: Some(out),
        },
        Endpoint {
            block: b,
            port: Some(inp),
        },
    );
    let c = d
        .connect(&mut ids, ends.0, ends.1, Interface::Spi, "")
        .unwrap();
    let route = d.route(d.connection(c).unwrap()).unwrap();
    assert_eq!(route, [at(40.0, 10.0), at(120.0, 10.0), at(120.0, 100.0)]);
}

#[test]
fn the_route_is_the_same_every_time() {
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, _, _, load]) = row_of_four(&mut ids);
    let c = d
        .connect(
            &mut ids,
            edge(power_in),
            edge(load),
            Interface::Signal,
            "EN",
        )
        .unwrap();
    let link = d.connection(c).unwrap().clone();
    let first = d.route(&link).unwrap();
    assert_eq!(d.route(&link).unwrap(), first);
    for blk in &d.blocks {
        if blk.id != power_in && blk.id != load {
            for w in first.windows(2) {
                assert!(!passes_through(w[0], w[1], blk), "{first:?}");
            }
        }
    }
}

#[test]
fn a_connection_with_no_way_around_keeps_the_plain_route() {
    // B sits right against A, so the route cannot leave A clear of it.
    let mut ids = SequentialIds::default();
    let mut d = BlockDiagram::new();
    let a = d
        .add_block(&mut ids, BlockFields::named("A", at(0.0, 0.0)))
        .unwrap();
    let _b = d
        .add_block(&mut ids, BlockFields::named("B", at(41.0, -10.0)))
        .unwrap();
    let c_block = d
        .add_block(&mut ids, BlockFields::named("C", at(120.0, 0.0)))
        .unwrap();
    let c = d
        .connect(&mut ids, edge(a), edge(c_block), Interface::Signal, "")
        .unwrap();
    let route = d.route(d.connection(c).unwrap()).unwrap();
    assert_eq!(route.first(), Some(&at(40.0, 12.5)));
    assert_eq!(route.last(), Some(&at(120.0, 12.5)));
    assert!(right_angles(&route));
    assert_eq!(
        route,
        [
            at(40.0, 12.5),
            at(80.0, 12.5),
            at(80.0, 12.5),
            at(120.0, 12.5)
        ],
        "the plain route"
    );
}
