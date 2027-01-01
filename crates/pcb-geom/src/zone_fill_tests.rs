use super::*;
use crate::rect::RectNm;
use crate::shape::Shape;
use crate::transform::pad_shape;
use signex_types::pcb::{Footprint, Pad, PadNet, PadShape, PadType, Point, Segment};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_layer::{CopperLayer, InnerCopper, PcbLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbKeepout};
use signex_types::sketch::attr::KeepoutKinds;
use signex_types::zone_cutout::POUR_CUTOUT_FILL;
use signex_types::zone_keepout::KEEPOUT_FILL;
use signex_types::zone_pour::POUR_FILL;

const MM: i64 = 1_000_000;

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

fn zone(n: u128, net: u32, fill: &str, layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    Zone {
        uuid: Uuid::from_u128(n),
        net,
        net_name: String::new(),
        layer: layer.into(),
        outline: vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ],
        holes: Vec::new(),
        priority: 0,
        fill_type: fill.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.5,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        unknown: Default::default(),
        locked: false,
    }
}

/// A net-1 pour over (-10,-10)..(10,10) on the top copper, clearance 0.5,
/// with `pads` on a footprint at the origin.
fn board(pads: Vec<Pad>) -> PcbBoard {
    let footprint = Footprint {
        uuid: Uuid::from_u128(100),
        reference: "U1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(0.0, 0.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        pads,
        graphics: Vec::new(),
        properties: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    };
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
        footprints: vec![footprint],
        segments: Vec::new(),
        vias: Vec::new(),
        zones: vec![zone(
            1,
            1,
            POUR_FILL,
            "TopCopper",
            (-10.0, -10.0, 10.0, 10.0),
        )],
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn pieces(board: &PcbBoard) -> Vec<Polygon> {
    zone_fills(board)
        .of(0)
        .expect("the pour is filled")
        .pieces
        .clone()
}

fn twice_area(pieces: &[Polygon]) -> i128 {
    pieces.iter().map(Polygon::twice_area).sum()
}

const FULL: i128 = 2 * (20 * MM as i128) * (20 * MM as i128);

#[test]
fn a_pour_with_nothing_on_it_fills_its_outline() {
    let fill = pieces(&board(Vec::new()));
    assert_eq!(fill.len(), 1);
    assert_eq!(twice_area(&fill), FULL);
}

#[test]
fn copper_of_another_net_is_cut_out_with_the_clearance_and_no_closer() {
    let b = board(vec![pad(1, 0.0, 2)]);
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1);
    let pad_copper = pad_shape(&b.footprints[0], &b.footprints[0].pads[0]).unwrap();
    let clearance = MM / 2;
    let near = pad_copper.clone().inflated(clearance - 1);
    for p in &fill[0].holes[0] {
        assert!(!near.contains(*p, 0), "{p:?} inside the clearance");
        // ... and not much further: the hole hugs the clearance, its
        // corners square.
        assert!(
            pad_copper.contains(*p, clearance + MM / 50),
            "{p:?} too far out"
        );
    }
}

/// Whether the fill's first hole holds `p`, in mm in `pad`'s own frame.
fn void_at(fill: &[Polygon], pad: &Shape, p: (f64, f64)) -> bool {
    let Shape::Rect {
        center,
        rotation_deg,
        ..
    } = *pad
    else {
        panic!("a rectangular pad: {pad:?}");
    };
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let (x, y) = (p.0 * MM as f64, p.1 * MM as f64);
    let at = PointNm::new(
        center.x + (x * cos - y * sin).round() as i64,
        center.y + (x * sin + y * cos).round() as i64,
    );
    crate::shape_overlap::point_in_polygon(&fill[0].holes[0], at)
}

/// A rectangular pad's void is the pad pushed out by the clearance with
/// square corners (Caner, 2027-01-01): each side as wide as the clearance,
/// and the corner of the pushed-out pad void too.
#[test]
fn a_rectangular_pad_is_cleared_with_square_corners() {
    let b = board(vec![pad(1, 0.0, 2)]);
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1);
    // The 0.5 mm half side and the 0.5 mm clearance.
    let (low, high) = (PointNm::new(-MM, -MM), PointNm::new(MM, MM));
    let bounds = RectNm::bounding(fill[0].holes[0].iter().copied());
    assert_eq!(bounds, Some(RectNm::new(low, high)));
    assert_eq!(twice_area(&fill), FULL - square(2.0));
    let pad_copper = pad_shape(&b.footprints[0], &b.footprints[0].pads[0]).unwrap();
    assert!(void_at(&fill, &pad_copper, (0.999, 0.999)), "corner");
    assert!(
        !void_at(&fill, &pad_copper, (1.001, 0.999)),
        "past the side"
    );
}

/// The same for a turned pad of two sides: square corners, sides the
/// clearance wide, within the nm its turned corners round by.
#[test]
fn a_turned_rectangular_pad_is_cleared_with_square_corners() {
    let mut turned = pad(1, 0.0, 2);
    turned.size = Point::new(2.0, 1.0);
    turned.rotation = 30.0;
    let b = board(vec![turned]);
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1);
    let pad_copper = pad_shape(&b.footprints[0], &b.footprints[0].pads[0]).unwrap();
    assert!(
        matches!(pad_copper, Shape::Rect { rotation_deg, .. } if rotation_deg.rem_euclid(90.0) != 0.0),
        "{pad_copper:?}"
    );
    // 3 mm by 2 mm: the pad and 0.5 mm on each side.
    let void = 2 * 3 * 2 * (MM as i128) * (MM as i128);
    let rounding = 2 * 10 * (MM as i128) * 4;
    assert!((FULL - twice_area(&fill) - void).abs() <= rounding);
    let clearance = MM / 2;
    let near = pad_copper.clone().inflated(clearance - 1);
    for p in &fill[0].holes[0] {
        assert!(!near.contains(*p, 0), "{p:?} inside the clearance");
        assert!(pad_copper.contains(*p, clearance + 3), "{p:?} too far out");
    }
    for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let corner = (sx * 1.499, sy * 0.999);
        assert!(void_at(&fill, &pad_copper, corner), "corner {corner:?}");
    }
    // Across the middle of each side: void to the clearance, copper past it.
    assert!(void_at(&fill, &pad_copper, (0.0, 0.9995)));
    assert!(!void_at(&fill, &pad_copper, (0.0, 1.0005)));
    assert!(void_at(&fill, &pad_copper, (1.4995, 0.0)));
    assert!(!void_at(&fill, &pad_copper, (1.5005, 0.0)));
}

#[test]
fn copper_of_the_pours_own_net_is_filled_over_solidly() {
    let fill = pieces(&board(vec![pad(1, 0.0, 1)]));
    assert_eq!(fill.len(), 1);
    assert!(fill[0].holes.is_empty(), "no relief, no cut");
    assert_eq!(twice_area(&fill), FULL);
}

#[test]
fn a_pad_of_no_net_is_cleared_like_any_other_net() {
    let mut no_net = pad(1, 0.0, 0);
    no_net.net = None;
    assert_eq!(pieces(&board(vec![no_net]))[0].holes.len(), 1);
}

#[test]
fn copper_on_another_layer_is_not_cut() {
    let mut b = board(Vec::new());
    b.segments.push(Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(7),
        start: Point::new(-20.0, 0.0),
        end: Point::new(20.0, 0.0),
        width: 0.25,
        layer: "BottomCopper".into(),
        net: 2,
        unknown_columns: Default::default(),
    });
    assert_eq!(twice_area(&pieces(&b)), FULL);
    b.segments[0].layer = "TopCopper".into();
    assert_eq!(pieces(&b).len(), 2, "a track across splits the pour");
}

#[test]
fn a_keepout_on_the_layer_and_the_pours_own_holes_are_left_empty() {
    let mut b = board(Vec::new());
    b.zones[0].holes = vec![vec![
        Point::new(-8.0, -8.0),
        Point::new(-6.0, -8.0),
        Point::new(-6.0, -6.0),
        Point::new(-8.0, -6.0),
    ]];
    b.zones
        .push(zone(2, 0, KEEPOUT_FILL, "TopCopper", (6.0, 6.0, 8.0, 8.0)));
    b.zones.push(zone(
        3,
        0,
        KEEPOUT_FILL,
        "BottomCopper",
        (-8.0, 6.0, -6.0, 8.0),
    ));
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(
        fill[0].holes.len(),
        2,
        "the hole and the top keepout, not the bottom one"
    );
    // The pour's own 2 mm hole as drawn; the keepout's 2 mm square grown
    // by the 0.5 mm clearance (#4419).
    assert_near(twice_area(&fill), FULL - square(2.0) - grown_square(2.0));
}

/// Twice the area of a `side` mm square, in nm squared.
fn square(side: f64) -> i128 {
    let side = (side * MM as f64) as i128;
    2 * side * side
}

/// Twice the area of a `side` mm square grown by the pours' 0.5 mm
/// clearance (#4419): its sides pushed out, its corners rounded.
fn grown_square(side: f64) -> i128 {
    let grown = side * side + 4.0 * side * 0.5 + std::f64::consts::PI * 0.25;
    (2.0 * grown * (MM * MM) as f64) as i128
}

/// `actual` within 0.05 mm squared of `expected` (both twice areas): the
/// offset's chords, and the chord sag it adds back.
fn assert_near(actual: i128, expected: i128) {
    let tolerance = (2.0 * 0.05 * (MM * MM) as f64) as i128;
    assert!(
        (actual - expected).abs() < tolerance,
        "{actual} is not near {expected}"
    );
}

/// #4345, "a hole is a hole" (Caner, 2026-12-27): a keepout's hole keeps
/// nothing out, so the pour fills it. The keepout (2..8 mm square) with a
/// hole (4..6) leaves an island of copper in its middle; before, the hole
/// was dropped and the whole square stayed empty. Since #4419 the copper
/// keeps the 0.5 mm clearance from the keepout, so the island is the 1 mm
/// square 4.5..5.5.
#[test]
fn a_pour_fills_a_keepouts_hole() {
    let mut b = board(Vec::new());
    let mut keepout = zone(2, 0, KEEPOUT_FILL, "TopCopper", (2.0, 2.0, 8.0, 8.0));
    keepout.holes = vec![vec![
        Point::new(4.0, 4.0),
        Point::new(6.0, 4.0),
        Point::new(6.0, 6.0),
        Point::new(4.0, 6.0),
    ]];
    b.zones.push(keepout);
    let fill = pieces(&b);
    assert_eq!(
        fill.len(),
        2,
        "the pour and the island in the hole: {fill:?}"
    );
    assert_near(twice_area(&fill), FULL - grown_square(6.0) + square(1.0));
}

/// A keepout with no hole keeps all of its square clear, as before, and
/// the clearance round it (#4419).
#[test]
fn a_keepout_without_a_hole_keeps_its_area_clear() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 0, KEEPOUT_FILL, "TopCopper", (2.0, 2.0, 8.0, 8.0)));
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1);
    assert_near(twice_area(&fill), FULL - grown_square(6.0));
}

/// #4419 (Caner, 2026-12-30: pours keep their clearance from keepouts):
/// the copper stops the pour's clearance short of a keepout, and no
/// further; before, it ran up to the keepout's edge.
#[test]
fn a_pour_keeps_its_clearance_from_a_keepout() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 0, KEEPOUT_FILL, "TopCopper", (2.0, 2.0, 8.0, 8.0)));
    let fill = pieces(&b);
    let at = |x: f64| PointNm::new((x * MM as f64) as i64, 5 * MM);
    let copper = |x: f64| fill.iter().any(|p| p.contains_point(at(x)));
    assert!(!copper(8.4), "inside the clearance");
    assert!(copper(8.6), "past the clearance");
}

/// A board-sketch keepout that forbids pours is grown the same way; one
/// that forbids neither copper nor pours keeps nothing out, as before.
#[test]
fn a_sketch_keepout_keeps_the_clearance_only_when_it_forbids_pours() {
    let keepout = |no_pours: bool| PcbKeepout {
        uuid: Uuid::from_u128(9),
        boundary: vec![
            Point::new(2.0, 2.0),
            Point::new(8.0, 2.0),
            Point::new(8.0, 8.0),
            Point::new(2.0, 8.0),
        ],
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: KeepoutKinds {
            no_pours,
            ..KeepoutKinds::default()
        },
    };
    let with = |no_pours: bool| {
        let mut b = board(Vec::new());
        b.sketch = Some(BoardSketch {
            keepouts: vec![keepout(no_pours)],
            ..Default::default()
        });
        twice_area(&pieces(&b))
    };
    assert_near(with(true), FULL - grown_square(6.0));
    assert_eq!(with(false), FULL);
}

/// A sketch keepout drawn as a figure-eight, crossing itself at the
/// origin: a big lobe to the left and a small one, wound the other way, to
/// the right. Both keep the pour out. Grown from the raw ring, the offset's
/// positive rule dropped the small lobe and the pour filled it.
#[test]
fn a_figure_eight_sketch_keepout_keeps_both_lobes_clear() {
    let mut b = board(Vec::new());
    b.sketch = Some(BoardSketch {
        keepouts: vec![PcbKeepout {
            uuid: Uuid::from_u128(9),
            boundary: vec![
                Point::new(-6.0, 3.0),
                Point::new(-6.0, -3.0),
                Point::new(3.0, 1.5),
                Point::new(3.0, -1.5),
            ],
            layers: vec![PcbLayer::Copper(CopperLayer::Top)],
            forbids: KeepoutKinds {
                no_pours: true,
                ..KeepoutKinds::default()
            },
        }],
        ..Default::default()
    });
    let fill = pieces(&b);
    let at = |x: f64| PointNm::new((x * MM as f64) as i64, 0);
    let copper = |x: f64| fill.iter().any(|p| p.contains_point(at(x)));
    assert!(!copper(-4.0), "in the big lobe");
    assert!(!copper(2.0), "in the small lobe");
    assert!(!copper(3.3), "in the small lobe's clearance");
    assert!(copper(4.0), "past the small lobe");
}

/// A sketch keepout on two layers keeps the clearance on the second one
/// too: an Inner1 pour under a Top + Inner1 keepout stops short of it.
#[test]
fn a_keepout_on_two_layers_keeps_the_clearance_on_its_second_layer() {
    let inner1 = CopperLayer::Inner(InnerCopper::new(1).expect("an inner layer"));
    let mut b = board(Vec::new());
    b.zones[0] = zone(1, 1, POUR_FILL, "Inner1Copper", (-10.0, -10.0, 10.0, 10.0));
    b.sketch = Some(BoardSketch {
        keepouts: vec![PcbKeepout {
            uuid: Uuid::from_u128(9),
            boundary: vec![
                Point::new(2.0, 2.0),
                Point::new(8.0, 2.0),
                Point::new(8.0, 8.0),
                Point::new(2.0, 8.0),
            ],
            layers: vec![PcbLayer::Copper(CopperLayer::Top), PcbLayer::Copper(inner1)],
            forbids: KeepoutKinds {
                no_pours: true,
                ..KeepoutKinds::default()
            },
        }],
        ..Default::default()
    });
    assert_near(twice_area(&pieces(&b)), FULL - grown_square(6.0));
}

/// #4355: a keepout zone that forbids only vias does not cut the pour; one
/// that forbids pours keeps its square clear, as an all-copper one does.
#[test]
fn a_vias_only_keepout_zone_does_not_cut_the_pour() {
    let mut b = board(Vec::new());
    let mut vias_only = zone(2, 0, KEEPOUT_FILL, "TopCopper", (2.0, 2.0, 8.0, 8.0));
    vias_only.keepout_forbids = Some(signex_types::sketch::attr::KeepoutKinds {
        no_vias: true,
        ..Default::default()
    });
    b.zones.push(vias_only);
    assert_eq!(twice_area(&pieces(&b)), FULL);
}

#[test]
fn a_pours_keepout_zone_cuts_the_pour() {
    let mut b = board(Vec::new());
    let mut pours = zone(2, 0, KEEPOUT_FILL, "TopCopper", (2.0, 2.0, 8.0, 8.0));
    pours.keepout_forbids = Some(signex_types::sketch::attr::KeepoutKinds {
        no_pours: true,
        ..Default::default()
    });
    b.zones.push(pours);
    // #4419: the pour keeps its clearance from a keepout that forbids pours.
    assert_near(twice_area(&pieces(&b)), FULL - grown_square(6.0));
}

/// #4355: a part's own keepout that forbids pours keeps its placed square
/// clear of the pour, wherever the part stands.
#[test]
fn a_parts_own_pours_keepout_cuts_the_pour_where_the_part_stands() {
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};
    let mut b = board(Vec::new());
    // The fixture's one footprint, its pads taken away.
    let mut part = b.footprints[0].clone();
    part.pads.clear();
    part.position = Point::new(2.0, 2.0);
    part.keepouts = vec![signex_types::pcb_sketch::PcbKeepout {
        uuid: uuid::Uuid::from_u128(0x78),
        boundary: [(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)]
            .iter()
            .map(|&(x, y)| Point::new(x, y))
            .collect(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: signex_types::sketch::attr::KeepoutKinds {
            no_pours: true,
            ..Default::default()
        },
    }];
    b.footprints = vec![part];
    // #4419: the placed square plus the clearance.
    assert_near(twice_area(&pieces(&b)), FULL - grown_square(6.0));
}

/// #2871: a pour cutout on the pour's layer is left empty as drawn, with no
/// clearance round it, and the pour's outline is not touched; one on another
/// layer is not; moved off the pour or removed, the copper comes back.
#[test]
fn a_pour_cutout_on_the_layer_is_left_empty_and_the_outline_kept() {
    let mut b = board(Vec::new());
    let outline = b.zones[0].outline.clone();
    b.zones.push(zone(
        2,
        0,
        POUR_CUTOUT_FILL,
        "TopCopper",
        (2.0, 2.0, 4.0, 5.0),
    ));
    b.zones.push(zone(
        3,
        0,
        POUR_CUTOUT_FILL,
        "BottomCopper",
        (-8.0, -8.0, -6.0, -6.0),
    ));
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1, "the top cutout, not the bottom one");
    assert_eq!(
        twice_area(&fill),
        FULL - 2 * (2 * MM as i128) * (3 * MM as i128)
    );
    assert_eq!(b.zones[0].outline, outline, "the outline is not edited");

    let mut removed = b.clone();
    removed.zones.remove(1);
    assert_eq!(
        twice_area(&pieces(&removed)),
        FULL,
        "removed, the copper is back"
    );
    for p in &mut b.zones[1].outline {
        p.x += 20.0;
    }
    assert_eq!(
        twice_area(&pieces(&b)),
        FULL,
        "moved off, the copper is back"
    );
}

#[test]
fn a_solid_zone_of_another_net_is_cleared_and_one_of_the_same_net_is_not() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 2, "solid", "TopCopper", (-1.0, -1.0, 1.0, 1.0)));
    let fill = pieces(&b);
    let hole = RectNm::bounding(fill[0].holes[0].iter().copied()).unwrap();
    assert!(
        hole.min.x <= -3 * MM / 2 && hole.max.x >= 3 * MM / 2,
        "{hole:?}"
    );
    b.zones[1].net = 1;
    assert!(pieces(&b)[0].holes.is_empty());
}

#[test]
fn the_minimum_thickness_drops_a_neck_too_thin_to_make() {
    let mut b = board(Vec::new());
    // Two tracks of net 2 leave a 0.2 mm neck at x = 0 across the pour.
    for (n, y0, y1) in [(7, -20.0, -0.75), (8, 0.75, 20.0)] {
        b.segments.push(Segment {
            locked: false,
            attributes: Default::default(),
            uuid: Uuid::from_u128(n),
            start: Point::new(0.0, y0),
            end: Point::new(0.0, y1),
            width: 0.1,
            layer: "TopCopper".into(),
            net: 2,
            unknown_columns: Default::default(),
        });
    }
    // The gap between track ends is 1.5 mm less 0.1 width less 2 x 0.5
    // clearance: about 0.4 mm of copper.
    assert_eq!(pieces(&b).len(), 1, "joined through the neck");
    b.zones[0].min_thickness = 0.6;
    assert_eq!(pieces(&b).len(), 2, "the neck is gone");
}

/// A pour with no pads or tracks, outlined as `ring` in mm.
fn pour_shaped(ring: &[(f64, f64)]) -> PcbBoard {
    let mut b = board(Vec::new());
    b.zones[0].outline = ring.iter().map(|&(x, y)| Point::new(x, y)).collect();
    b
}

/// Two 10 mm squares, x -11..-1 and 1..11, joined by a 0.1 mm wide bridge.
fn dumbbell() -> PcbBoard {
    pour_shaped(&[
        (-11.0, -5.0),
        (-1.0, -5.0),
        (-1.0, -0.05),
        (1.0, -0.05),
        (1.0, -5.0),
        (11.0, -5.0),
        (11.0, 5.0),
        (1.0, 5.0),
        (1.0, 0.05),
        (-1.0, 0.05),
        (-1.0, 5.0),
        (-11.0, 5.0),
    ])
}

#[test]
fn a_neck_width_cuts_a_bridge_narrower_than_it() {
    let mut b = dumbbell();
    assert_eq!(pieces(&b).len(), 1, "joined through the bridge");
    b.zones[0].neck_width = 0.05;
    assert_eq!(pieces(&b).len(), 1, "the bridge is wider than 0.05 mm");
    b.zones[0].neck_width = 0.2;
    let cut = pieces(&b);
    assert_eq!(cut.len(), 2, "the 0.1 mm bridge is gone");
    let squares = 2 * 2 * (10 * MM as i128) * (10 * MM as i128);
    let area = twice_area(&cut);
    assert!(area <= squares && squares - area < 2 * MM as i128 * MM as i128 / 10);
}

#[test]
fn a_neck_width_keeps_a_wide_pour_whole() {
    let mut b = board(Vec::new());
    b.zones[0].neck_width = 0.2;
    let area = twice_area(&pieces(&b));
    // Only the corners the opening rounds are lost.
    assert!(area <= FULL && FULL - area < MM as i128 * MM as i128 / 10);
    assert_eq!(pieces(&b).len(), 1);
}

#[test]
fn a_piece_a_neck_cut_leaves_small_is_then_dropped_as_an_island() {
    // A 100 sq mm square and a 4 sq mm one joined by a 0.1 mm bridge.
    let mut b = pour_shaped(&[
        (-11.0, -5.0),
        (-1.0, -5.0),
        (-1.0, -0.05),
        (1.0, -0.05),
        (1.0, -1.0),
        (3.0, -1.0),
        (3.0, 1.0),
        (1.0, 1.0),
        (1.0, 0.05),
        (-1.0, 0.05),
        (-1.0, 5.0),
        (-11.0, 5.0),
    ]);
    b.zones[0].min_island_area = 10.0;
    let joined = zone_fills(&b);
    let fill = joined.of(0).expect("filled");
    assert_eq!((fill.pieces.len(), fill.islands.len()), (1, 0), "one piece");
    b.zones[0].neck_width = 0.2;
    let cut = zone_fills(&b);
    let fill = cut.of(0).expect("filled");
    assert_eq!((fill.pieces.len(), fill.islands.len()), (1, 1));
    // The small square less its rounded corners.
    let small = fill.islands[0].twice_area();
    let four_mm2 = 2 * 4 * MM as i128 * MM as i128;
    assert!(small <= four_mm2 && four_mm2 - small < four_mm2 / 100);
}

#[test]
fn only_a_pour_on_a_copper_layer_is_filled() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 1, "solid", "TopCopper", (0.0, 0.0, 1.0, 1.0)));
    b.zones
        .push(zone(3, 1, POUR_FILL, "TopOverlay", (0.0, 0.0, 1.0, 1.0)));
    let fills = zone_fills(&b);
    assert!(fills.of(0).is_some());
    assert!(fills.of(1).is_none(), "solid copper is not a pour");
    assert!(fills.of(2).is_none(), "no copper layer");
    assert_eq!(fills.iter().count(), 1);
}

#[test]
fn the_pour_clearance_falls_back_to_the_board_then_the_default() {
    let mut b = board(vec![pad(1, 0.0, 2)]);
    b.zones[0].clearance = 0.0;
    let hole_width = |b: &PcbBoard| {
        let fill = pieces(b);
        let r = RectNm::bounding(fill[0].holes[0].iter().copied()).unwrap();
        r.width()
    };
    // Default 0.2 mm: 1 mm pad + 2 x 0.2.
    let w = hole_width(&b);
    assert!((7 * MM / 5..7 * MM / 5 + MM / 50).contains(&w), "{w}");
    b.setup = Some(signex_types::pcb::PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.3,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    });
    let w = hole_width(&b);
    assert!((8 * MM / 5..8 * MM / 5 + MM / 50).contains(&w), "{w}");
}

/// A net-2 track along y = `y` across the whole pour.
fn track_across(n: u128, y: f64) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(n),
        start: Point::new(-20.0, y),
        end: Point::new(20.0, y),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 2,
        unknown_columns: Default::default(),
    }
}

/// The bounds of every piece of the pour at `index`.
fn fill_bounds(board: &PcbBoard, index: usize) -> RectNm {
    let fills = zone_fills(board);
    let fill = fills.of(index).expect("filled");
    RectNm::bounding(fill.pieces.iter().flat_map(|p| p.outer.iter().copied())).expect("copper")
}

/// #2216: a pour of another net that fills later keeps the clearance from
/// the fill of the pour filled first; a higher priority fills first, and
/// equal priorities fill in board order.
#[test]
fn a_higher_priority_pour_fills_first_and_the_other_keeps_clear_of_it() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 2, POUR_FILL, "TopCopper", (0.0, -10.0, 20.0, 10.0)));
    // Equal priority: the first pour fills first, the second clears it.
    assert_eq!(twice_area(&pieces(&b)), FULL);
    let second = fill_bounds(&b, 1);
    assert!(
        (21 * MM / 2..21 * MM / 2 + MM / 50).contains(&second.min.x),
        "{second:?}"
    );
    // The second pour on a higher priority fills first.
    b.zones[1].priority = 3;
    let first = fill_bounds(&b, 0);
    assert!(
        (-MM / 2 - MM / 50..=-MM / 2).contains(&first.max.x),
        "{first:?}"
    );
    assert_eq!(fill_bounds(&b, 1).min.x, 0, "the higher one is whole");
}

/// Mockup row 178: the fill order the Polygon Manager shows is the one the
/// fill uses: a higher priority first, then board order, no shelved pour
/// and no zone that is not a pour.
#[test]
fn the_pour_fill_order_is_priority_then_board_order_without_shelved_pours() {
    let mut b = board(Vec::new());
    for n in 2..=4 {
        b.zones
            .push(zone(n, 2, POUR_FILL, "TopCopper", (0.0, 0.0, 1.0, 1.0)));
    }
    b.zones
        .push(zone(5, 2, "solid", "TopCopper", (0.0, 0.0, 1.0, 1.0)));
    assert_eq!(pour_fill_order(&b), [0, 1, 2, 3]);
    b.zones[2].priority = 4;
    b.zones[3].priority = 1;
    assert_eq!(pour_fill_order(&b), [2, 3, 0, 1]);
    b.zones[3].shelved = true;
    assert_eq!(pour_fill_order(&b), [2, 0, 1]);
}

/// #2216: pours of one net may overlap; neither clears the other.
#[test]
fn pours_of_one_net_overlap() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 1, POUR_FILL, "TopCopper", (0.0, -10.0, 20.0, 10.0)));
    let fills = zone_fills(&b);
    assert_eq!(twice_area(&fills.of(0).expect("filled").pieces), FULL);
    assert_eq!(twice_area(&fills.of(1).expect("filled").pieces), FULL);
}

/// #2523: a shelved pour has no fill and does not clear other pours; once
/// unshelved it fills and clears again.
#[test]
fn a_shelved_pour_has_no_fill_and_does_not_clear_other_pours() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 2, POUR_FILL, "TopCopper", (0.0, -10.0, 20.0, 10.0)));
    b.zones[1].priority = 5;
    b.zones[1].shelved = true;
    let fills = zone_fills(&b);
    assert!(fills.of(1).is_none(), "a shelved pour holds no copper");
    assert_eq!(
        twice_area(&fills.of(0).expect("filled").pieces),
        FULL,
        "the other pour fills its whole outline"
    );

    b.zones[1].shelved = false;
    let fills = zone_fills(&b);
    assert_eq!(fills.of(1).expect("filled again").pieces.len(), 1);
    assert!(twice_area(&fills.of(0).expect("filled").pieces) < FULL);

    // Shelving the only pour leaves nothing to fill.
    let mut alone = board(Vec::new());
    alone.zones[0].shelved = true;
    assert!(zone_fills(&alone).is_empty());
}

/// #2506: an unfilled pour has no fill, clears no other pour and is listed
/// as not filled until Repour (unlike a shelved one); once its flag is
/// cleared it fills and clears again.
#[test]
fn an_unfilled_pour_has_no_fill_does_not_clear_and_is_listed_as_not_filled() {
    let mut b = board(Vec::new());
    b.zones
        .push(zone(2, 2, POUR_FILL, "TopCopper", (0.0, -10.0, 20.0, 10.0)));
    b.zones[1].priority = 5;
    b.zones[1].unfilled = true;
    let fills = zone_fills(&b);
    assert!(fills.of(1).is_none(), "an unfilled pour holds no copper");
    assert_eq!(fills.unfilled(1), Some(Unfilled::UntilRepour));
    assert_eq!(fills.unfilled_pours().len(), 1);
    assert_eq!(
        twice_area(&fills.of(0).expect("filled").pieces),
        FULL,
        "the other pour fills its whole outline"
    );
    assert_eq!(pour_fill_order(&b), vec![1, 0], "it keeps its place");

    b.zones[1].unfilled = false;
    let fills = zone_fills(&b);
    assert_eq!(fills.of(1).expect("filled again").pieces.len(), 1);
    assert_eq!(fills.unfilled(1), None);
    assert!(twice_area(&fills.of(0).expect("filled").pieces) < FULL);

    // A shelved pour that is also flagged unfilled is shelved: not listed.
    b.zones[1].unfilled = true;
    b.zones[1].shelved = true;
    assert_eq!(zone_fills(&b).unfilled(1), None);
}

/// #2216: a pour on another layer does not clear this one.
#[test]
fn a_pour_on_another_layer_is_not_cleared() {
    let mut b = board(Vec::new());
    b.zones.push(zone(
        2,
        2,
        POUR_FILL,
        "BottomCopper",
        (0.0, -10.0, 20.0, 10.0),
    ));
    b.zones[1].priority = 5;
    assert_eq!(twice_area(&pieces(&b)), FULL);
}

/// #2216: a fill stays inside the board outline.
#[test]
fn a_fill_is_clipped_to_the_board_outline() {
    let mut b = board(Vec::new());
    b.outline = vec![
        Point::new(-5.0, -5.0),
        Point::new(5.0, -5.0),
        Point::new(5.0, 5.0),
        Point::new(-5.0, 5.0),
    ];
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(twice_area(&fill), 2 * (10 * MM as i128) * (10 * MM as i128));
    // No outline: nothing clips it.
    b.outline.clear();
    assert_eq!(twice_area(&pieces(&b)), FULL);
}

/// #2216: a through cutout of the board sketch is left out of the fill; a
/// cutout that does not go through the board is not.
#[test]
fn a_fill_leaves_out_the_boards_through_cutouts() {
    use signex_types::pcb_sketch::{BoardSketch, PcbCutout};

    let mut b = board(Vec::new());
    b.outline = vec![
        Point::new(-5.0, -5.0),
        Point::new(5.0, -5.0),
        Point::new(5.0, 5.0),
        Point::new(-5.0, 5.0),
    ];
    let opening = PcbCutout {
        uuid: Uuid::from_u128(50),
        boundary: vec![
            Point::new(-1.0, -1.0),
            Point::new(1.0, -1.0),
            Point::new(1.0, 1.0),
            Point::new(-1.0, 1.0),
        ],
        edge_radius: 0.0,
        through: true,
        depth: None,
        side: Default::default(),
    };
    b.sketch = Some(BoardSketch {
        cutouts: vec![opening],
        ..Default::default()
    });
    let (ten, two) = (10 * MM as i128, 2 * MM as i128);
    assert_eq!(twice_area(&pieces(&b)), 2 * (ten * ten - two * two));
    b.sketch.as_mut().expect("sketch").cutouts[0].through = false;
    assert_eq!(twice_area(&pieces(&b)), 2 * ten * ten);
}

/// #2216: an island smaller than the pour's minimum area is dropped and
/// counted; a bigger one stays.
#[test]
fn an_island_below_the_minimum_area_is_dropped() {
    let mut b = board(Vec::new());
    // The track at y = 8 leaves a strip about 20 x 1.375 mm (27.5 mm²) above.
    b.segments.push(track_across(7, 8.0));
    assert_eq!(pieces(&b).len(), 2);
    b.zones[0].min_island_area = 30.0;
    let fills = zone_fills(&b);
    let fill = fills.of(0).expect("filled");
    assert_eq!(fill.pieces.len(), 1);
    assert_eq!(fill.islands.len(), 1);
    b.zones[0].min_island_area = 20.0;
    assert_eq!(pieces(&b).len(), 2, "27.5 mm² is kept");
}

/// #2216: with dead-copper removal, an island touching no copper of the
/// pour's net is dropped; an island on a pad of the net stays. A pour with
/// no net keeps every island.
#[test]
fn an_island_touching_no_copper_of_the_net_is_dropped() {
    let mut b = board(vec![pad(1, 0.0, 1)]);
    b.segments.push(track_across(7, 8.0));
    b.zones[0].remove_dead_islands = true;
    let fills = zone_fills(&b);
    let fill = fills.of(0).expect("filled");
    assert_eq!(fill.pieces.len(), 1, "the strip above the track is dead");
    assert_eq!(fill.islands.len(), 1);
    let kept = RectNm::bounding(fill.pieces[0].outer.iter().copied()).expect("copper");
    assert!(kept.min.y < 0, "the piece holding the pad stays");

    b.zones[0].net = 0;
    assert_eq!(pieces(&b).len(), 2, "no net: nothing is dead");
}

/// #2216: the fill's area in mm².
#[test]
fn the_fill_area_is_in_square_millimetres() {
    let fills = zone_fills(&board(Vec::new()));
    let area = fills.of(0).expect("filled").area_mm2();
    assert!((area - 400.0).abs() < 1e-9, "{area}");
}

/// A free arc (#2373) of `net` on the top copper bowed through `mid`.
fn free_arc(n: u128, net: u32, start: (f64, f64), mid: (f64, f64), end: (f64, f64)) -> TrackArc {
    TrackArc {
        uuid: Uuid::from_u128(n),
        start: Point::new(start.0, start.1),
        mid: Point::new(mid.0, mid.1),
        end: Point::new(end.0, end.1),
        width: 0.2,
        layer: "TopCopper".into(),
        net,
        locked: false,
        end_cap: Default::default(),
    }
}

/// #2373: a free pad or copper arc of another net inside the pour is
/// cleared like a footprint's copper; one of the pour's own net is not.
#[test]
fn a_free_pad_or_arc_of_another_net_is_cleared() {
    let mut b = board(Vec::new());
    b.free.pads.push(pad(9, -5.0, 2));
    let fill = pieces(&b);
    assert_eq!(fill.len(), 1);
    assert_eq!(fill[0].holes.len(), 1, "the VCC free pad");
    let hole = RectNm::bounding(fill[0].holes[0].iter().copied()).unwrap();
    let w = hole.width();
    assert!(
        (2 * MM..2 * MM + MM / 50).contains(&w),
        "1 mm + 2 x 0.5: {w}"
    );

    b.free
        .arcs
        .push(free_arc(10, 2, (2.0, 0.0), (5.0, 3.0), (8.0, 0.0)));
    assert_eq!(pieces(&b)[0].holes.len(), 2, "and the VCC free arc");

    b.free.pads[0].net.as_mut().unwrap().number = 1;
    b.free.arcs[0].net = 1;
    assert!(pieces(&b)[0].holes.is_empty(), "GND copper is filled over");
}

/// #2401: a pad is cleared at its size on the pour's layer.
#[test]
fn a_pad_is_cleared_at_its_size_on_the_pours_layer() {
    let mut big_on_top = pad(1, 0.0, 2);
    big_on_top.layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
        top: Point::new(2.0, 2.0),
        middle: Point::new(1.0, 1.0),
        bottom: Point::new(1.0, 1.0),
    });
    let fill = pieces(&board(vec![big_on_top]));
    let hole = RectNm::bounding(fill[0].holes[0].iter().copied()).unwrap();
    let w = hole.width();
    assert!(
        (3 * MM..3 * MM + MM / 50).contains(&w),
        "2 mm + 2 x 0.5: {w}"
    );
}

/// #2373: an island tied to the pour's net only through a free pad or a
/// free copper arc of that net is alive.
#[test]
fn an_island_on_a_free_pad_or_arc_of_the_net_is_kept() {
    let mut b = board(vec![pad(1, 0.0, 1)]);
    b.segments.push(track_across(7, 8.0));
    b.zones[0].remove_dead_islands = true;
    assert_eq!(pieces(&b).len(), 1, "the strip above the track is dead");

    let mut free = pad(9, 0.0, 1);
    free.position = Point::new(0.0, 9.3);
    b.free.pads.push(free);
    assert_eq!(pieces(&b).len(), 2, "the GND free pad keeps the strip");

    b.free.pads.clear();
    b.free
        .arcs
        .push(free_arc(10, 1, (-3.0, 9.3), (0.0, 9.5), (3.0, 9.3)));
    assert_eq!(pieces(&b).len(), 2, "the GND free arc keeps the strip");
}

/// A pour with no fill says why (maintainer 2026-11-18).
#[test]
fn a_pour_with_no_fill_says_why() {
    let mut b = board(Vec::new());
    b.zones = vec![
        zone(1, 1, POUR_FILL, "TopSilkscreen", (0.0, 0.0, 5.0, 5.0)),
        zone(2, 1, POUR_FILL, "TopCopper", (0.0, 0.0, 5.0, 0.0)),
        zone(3, 1, POUR_FILL, "TopCopper", (0.0, 0.0, 5.0, 5.0)),
    ];
    b.zones[1].outline.truncate(2);
    let fills = zone_fills(&b);
    assert_eq!(fills.unfilled(0), Some(Unfilled::NoCopperLayer));
    assert_eq!(fills.unfilled(1), Some(Unfilled::Outline));
    assert_eq!(fills.unfilled(2), None, "the third one fills");
    assert!(fills.of(2).is_some());
    assert_eq!(fills.unfilled_pours().len(), 2);
}

/// #4012, #4013: of the reasons, only a fill that could not be computed is
/// a failure; a pour on no copper layer, an unfilled or shelved pour, and a
/// fill that computed with no copper (outside the board outline) are not.
#[test]
fn only_a_fill_that_could_not_be_computed_is_a_failure() {
    let mut b = board(Vec::new());
    b.outline = vec![
        Point::new(-20.0, -20.0),
        Point::new(20.0, -20.0),
        Point::new(20.0, 20.0),
        Point::new(-20.0, 20.0),
    ];
    b.zones = vec![
        zone(1, 1, POUR_FILL, "TopSilkscreen", (0.0, 0.0, 5.0, 5.0)),
        zone(2, 1, POUR_FILL, "TopCopper", (0.0, 0.0, 5.0, 5.0)),
        zone(3, 1, POUR_FILL, "TopCopper", (0.0, 0.0, 5.0, 5.0)),
        zone(4, 1, POUR_FILL, "BottomCopper", (0.0, 0.0, 5.0, 5.0)),
        zone(5, 1, POUR_FILL, "BottomCopper", (0.0, 0.0, 5.0, 5.0)),
        zone(6, 1, POUR_FILL, "BottomCopper", (30.0, 30.0, 35.0, 35.0)),
    ];
    b.zones[1].outline.truncate(2);
    b.zones[2].fill_mode = signex_types::zone_pour_shape::PourFillMode::Hatched;
    b.zones[2].hatch_width = 0.000_001;
    b.zones[2].hatch_gap = 0.000_001;
    b.zones[3].unfilled = true;
    b.zones[4].shelved = true;
    let fills = zone_fills(&b);
    assert!(fills.of(5).is_some_and(|f| f.pieces.is_empty()), "empty");
    assert_eq!(
        fills.failed_fills(),
        [
            FailedFill {
                zone: b.zones[1].uuid,
                why: Unfilled::Outline,
            },
            FailedFill {
                zone: b.zones[2].uuid,
                why: Unfilled::Hatch,
            },
        ]
    );
    assert!(Unfilled::Clearance.is_failure());
}

/// #2883: a rectangle drawn on the pour's copper layer is copper of no net;
/// the pour keeps its clearance from the rectangle's stroke. One on another
/// layer is not cut.
#[test]
fn a_pour_keeps_its_clearance_from_a_copper_rectangle() {
    let rectangle = |layer: &str| signex_types::pcb::BoardGraphic {
        uuid: Uuid::from_u128(60),
        graphic_type: "rect".into(),
        layer: layer.into(),
        width: 0.2,
        start: Some(Point::new(-5.0, -5.0)),
        end: Some(Point::new(5.0, 5.0)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled: false,
    };
    let filled = |b: &PcbBoard, x: f64| {
        let p = PointNm::from_mm(Point::new(x, 0.0), "p").unwrap();
        pieces(b).iter().any(|piece| piece.contains_point(p))
    };
    let mut b = board(Vec::new());
    b.graphics.push(rectangle("TopCopper"));
    // The stroke's outer edge is at x = 5.1; the clearance is 0.5.
    assert!(!filled(&b, 5.0), "not on the stroke");
    assert!(!filled(&b, 5.55), "not within the clearance");
    assert!(filled(&b, 6.0), "filled beyond it");
    assert!(twice_area(&pieces(&b)) < FULL);

    b.graphics = vec![rectangle("BottomCopper")];
    assert_eq!(twice_area(&pieces(&b)), FULL, "another layer is not cut");
}
