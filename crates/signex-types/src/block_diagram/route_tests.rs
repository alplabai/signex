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

/// Whether two level or upright segments share a stretch of line, or
/// cross each other.
fn meet(a: (Point, Point), b: (Point, Point)) -> bool {
    let span = |p: Point, q: Point| (p.x.min(q.x), p.x.max(q.x), p.y.min(q.y), p.y.max(q.y));
    let (ax0, ax1, ay0, ay1) = span(a.0, a.1);
    let (bx0, bx1, by0, by1) = span(b.0, b.1);
    ax0 <= bx1 + 1e-9 && bx0 <= ax1 + 1e-9 && ay0 <= by1 + 1e-9 && by0 <= ay1 + 1e-9
}

/// Whether the routes `r` and `s` touch anywhere.
fn routes_meet(r: &[Point], s: &[Point]) -> bool {
    r.windows(2)
        .any(|w| s.windows(2).any(|v| meet((w[0], w[1]), (v[0], v[1]))))
}

#[test]
fn connections_between_the_same_two_blocks_each_get_a_lane_and_a_label() {
    // #3385: "+5V" and "GND" from Power In to Regulator, as Show GND draws
    // them, lie a clearance apart, centred on the line one would take.
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let mut connect = |label| {
        d.connect(
            &mut ids,
            edge(power_in),
            edge(regulator),
            Interface::Power,
            label,
        )
        .unwrap()
    };
    let (five, gnd) = (connect("+5V"), connect("GND"));
    let routes = d.routes();
    let five = routes.get(five).unwrap().clone();
    let gnd = routes.get(gnd).unwrap().clone();
    let half = ROUTE_CLEARANCE_MM / 2.0;
    assert_eq!(five.points, [at(40.0, 12.5 + half), at(60.0, 12.5 + half)]);
    assert_eq!(gnd.points, [at(40.0, 12.5 - half), at(60.0, 12.5 - half)]);
    assert!(!routes_meet(&five.points, &gnd.points));
    assert_ne!(five.label, gnd.label, "each label at its own point");
    // The label and the hit test follow the drawn lane.
    for lane in [&five, &gnd] {
        let link = d.connection(lane.id).unwrap();
        assert_eq!(d.route(link).as_ref(), Some(&lane.points));
        assert_eq!(d.label_point(link), Some(lane.label));
        assert_eq!(d.connection_at(lane.label, 0.5), Some(lane.id));
    }
}

#[test]
fn lanes_of_blocks_at_different_heights_never_meet() {
    // The run between the two blocks steps down: each lane turns at its
    // own place, so neither the level runs nor the risers coincide, and a
    // connection drawn the other way runs in its own lane from its start.
    let mut ids = SequentialIds::default();
    let mut d = BlockDiagram::new();
    let a = d
        .add_block(&mut ids, BlockFields::named("A", at(0.0, 0.0)))
        .unwrap();
    let b = d
        .add_block(&mut ids, BlockFields::named("B", at(80.0, 15.0)))
        .unwrap();
    let links = [
        d.connect(&mut ids, edge(a), edge(b), Interface::Power, "+5V"),
        d.connect(&mut ids, edge(a), edge(b), Interface::Power, "GND"),
        d.connect(&mut ids, edge(b), edge(a), Interface::Signal, "PG"),
    ]
    .map(Result::unwrap);
    let routes: Vec<Vec<Point>> = links
        .iter()
        .map(|id| d.route(d.connection(*id).unwrap()).unwrap())
        .collect();
    for (i, r) in routes.iter().enumerate() {
        assert!(right_angles(r), "{r:?}");
        for s in &routes[i + 1..] {
            assert!(!routes_meet(r, s), "{r:?} meets {s:?}");
        }
    }
    let on_side =
        |p: Point, x: f64, top: f64| (p.x - x).abs() < 1e-9 && p.y > top && p.y < top + 25.0;
    for r in &routes[..2] {
        assert!(on_side(r[0], 40.0, 0.0), "starts on A's right: {r:?}");
        assert!(on_side(*r.last().unwrap(), 80.0, 15.0), "{r:?}");
    }
    let back = &routes[2];
    assert!(on_side(back[0], 80.0, 15.0), "PG starts on B: {back:?}");
    assert!(on_side(*back.last().unwrap(), 40.0, 0.0), "{back:?}");
    let labels: Vec<Point> = links
        .iter()
        .map(|id| d.label_point(d.connection(*id).unwrap()).unwrap())
        .collect();
    assert!(labels[0] != labels[1] && labels[1] != labels[2] && labels[0] != labels[2]);
}

#[test]
fn many_lanes_stay_on_the_side_of_a_small_block() {
    let mut ids = SequentialIds::default();
    let mut d = BlockDiagram::new();
    let mut small = BlockFields::named("A", at(0.0, 0.0));
    small.height_mm = 10.0;
    let a = d.add_block(&mut ids, small).unwrap();
    let b = d
        .add_block(&mut ids, BlockFields::named("B", at(80.0, 0.0)))
        .unwrap();
    let links: Vec<Uuid> = (0..5)
        .map(|i| {
            let label = format!("S{i}");
            d.connect(&mut ids, edge(a), edge(b), Interface::Signal, &label)
                .unwrap()
        })
        .collect();
    let starts: Vec<Point> = links
        .iter()
        .map(|id| d.route(d.connection(*id).unwrap()).unwrap()[0])
        .collect();
    for (i, p) in starts.iter().enumerate() {
        assert!(
            (p.x - 40.0).abs() < 1e-9 && p.y > 0.0 && p.y < 10.0,
            "{p:?}"
        );
        for q in &starts[i + 1..] {
            assert!((p.y - q.y).abs() > 1e-6, "{starts:?}");
        }
    }
}

#[test]
fn a_connection_on_a_port_keeps_its_own_route() {
    // Lanes are for edge-to-edge connections only: a port already gives a
    // connection its own end.
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let port = d
        .add_port(
            &mut ids,
            power_in,
            "OUT",
            PortSide::Right,
            5.0,
            PortDirection::Output,
        )
        .unwrap();
    let on_port = Endpoint {
        block: power_in,
        port: Some(port),
    };
    let c = d
        .connect(&mut ids, on_port, edge(regulator), Interface::Power, "+5V")
        .unwrap();
    let alone = d.route(d.connection(c).unwrap()).unwrap();
    d.connect(
        &mut ids,
        edge(power_in),
        edge(regulator),
        Interface::Power,
        "GND",
    )
    .unwrap();
    assert_eq!(d.route(d.connection(c).unwrap()).unwrap(), alone);
}

/// The box a label `width` x `height` mm takes when drawn `gap` mm off its
/// label point, on its side.
fn label_box(routed: &RoutedConnection, width: f64, height: f64, gap: f64) -> DiagramBox {
    let p = routed.label;
    let y = match routed.label_side {
        LabelSide::Above => p.y - gap - height,
        LabelSide::Below => p.y + gap,
    };
    DiagramBox {
        x: p.x - width / 2.0,
        y,
        width,
        height,
    }
}

/// Whether the segment `a`-`b` passes through the inside of `f`.
fn crosses_box(a: Point, b: Point, f: DiagramBox) -> bool {
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    x1 > f.x && x0 < f.x + f.width && y1 > f.y && y0 < f.y + f.height
}

fn boxes_meet(f: DiagramBox, g: DiagramBox) -> bool {
    f.x < g.x + g.width && g.x < f.x + f.width && f.y < g.y + g.height && g.y < f.y + f.height
}

/// #3466: no label of the lanes `lanes` is crossed by another connection's
/// route or meets another lane's label, whatever the label's height: the
/// lane below the others carries its label below.
fn assert_lane_labels_clear(d: &BlockDiagram, lanes: &[Uuid]) {
    let routes = d.routes();
    let all: Vec<&RoutedConnection> = (d.connections.iter())
        .filter_map(|c| routes.get(c.id))
        .collect();
    for height in [1.0, 2.0, 4.0, 6.0] {
        let boxes: Vec<(Uuid, DiagramBox)> = (lanes.iter())
            .map(|id| (*id, label_box(routes.get(*id).unwrap(), 8.0, height, 0.5)))
            .collect();
        for (i, (id, label)) in boxes.iter().enumerate() {
            for other in all.iter().filter(|r| r.id != *id) {
                let crossed = (other.points.windows(2)).any(|w| crosses_box(w[0], w[1], *label));
                assert!(!crossed, "{height} mm: {label:?} crossed by {other:?}");
            }
            for (_, next) in &boxes[i + 1..] {
                assert!(!boxes_meet(*label, *next), "{label:?} meets {next:?}");
            }
        }
    }
}

#[test]
fn the_middle_lanes_of_three_keep_their_label_above() {
    // #3466 (Caner, 2026-12-11): in a group of three or more lanes only the
    // lowest lane on the screen carries its label below.
    for count in [3, 4, 5] {
        let mut ids = SequentialIds::default();
        let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
        let lanes: Vec<Uuid> = (0..count)
            .map(|i| {
                let label = format!("R{i}");
                d.connect(
                    &mut ids,
                    edge(power_in),
                    edge(regulator),
                    Interface::Power,
                    &label,
                )
                .unwrap()
            })
            .collect();
        let routes = d.routes();
        let mut by_height: Vec<&RoutedConnection> =
            lanes.iter().map(|id| routes.get(*id).unwrap()).collect();
        by_height.sort_by(|a, b| a.label.y.total_cmp(&b.label.y));
        let (lowest, rest) = by_height.split_last().unwrap();
        assert_eq!(lowest.label_side, LabelSide::Below, "{count} lanes");
        for lane in rest {
            assert_eq!(lane.label_side, LabelSide::Above, "{count} lanes: {lane:?}");
        }
    }
}

#[test]
fn each_lane_label_sits_beside_its_own_lane_clear_of_the_others() {
    // Mockup row 171 with Show GND on: "+5V" and "GND" from Power In to
    // Regulator, and Power In's ground to MCU leaving between them.
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, mcu, _]) = row_of_four(&mut ids);
    let mut connect = |a, b, label| {
        d.connect(&mut ids, edge(a), edge(b), Interface::Power, label)
            .unwrap()
    };
    let five = connect(power_in, regulator, "+5V");
    let gnd = connect(power_in, regulator, "GND");
    connect(power_in, mcu, "GND");
    let routes = d.routes();
    assert_eq!(routes.get(five).unwrap().label_side, LabelSide::Below);
    assert_eq!(routes.get(gnd).unwrap().label_side, LabelSide::Above);
    for lane in [five, gnd] {
        let label = routes.get(lane).unwrap().label;
        assert_eq!(d.connection_at(label, 0.5), Some(lane), "on its own lane");
    }
    assert_lane_labels_clear(&d, &[five, gnd]);

    // A connection drawn the other way takes its side from its own lane.
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let five = d
        .connect(
            &mut ids,
            edge(power_in),
            edge(regulator),
            Interface::Power,
            "+5V",
        )
        .unwrap();
    let pg = d
        .connect(
            &mut ids,
            edge(regulator),
            edge(power_in),
            Interface::Signal,
            "PG",
        )
        .unwrap();
    assert_lane_labels_clear(&d, &[five, pg]);
}

#[test]
fn a_connection_drawn_alone_keeps_its_label_above() {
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
    assert_eq!(d.routes().get(c).unwrap().label_side, LabelSide::Above);
}

#[test]
fn a_lane_whose_partner_is_hidden_keeps_its_label_above() {
    // #3466 (Caner, 2026-12-12): mockup row 171 with Show GND off. "+5V"
    // and "GND" from Power In to Regulator; the hidden ground lane does not
    // count, so "+5V" is drawn as if alone. Its lane keeps its place.
    let mut ids = SequentialIds::default();
    let (mut d, [power_in, regulator, ..]) = row_of_four(&mut ids);
    let mut connect = |label| {
        d.connect(
            &mut ids,
            edge(power_in),
            edge(regulator),
            Interface::Power,
            label,
        )
        .unwrap()
    };
    let five = connect("+5V");
    let gnd = connect("GND");
    let all = d.routes();
    assert_eq!(all.get(five).unwrap().label_side, LabelSide::Below);
    let drawn = d.routes_drawn(&|c| c.id != gnd);
    let five_drawn = drawn.get(five).unwrap();
    assert_eq!(five_drawn.label_side, LabelSide::Above);
    assert_eq!(five_drawn.points, all.get(five).unwrap().points);
}
