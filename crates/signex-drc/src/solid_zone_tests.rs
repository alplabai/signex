//! #4155: a solid zone (a Fill or a Solid Region) is copper of its net in
//! the copper check. Against other nets' tracks, pads, vias and other
//! solid zones it is a `Short` party and a `Clearance` party; copper of its
//! own net stays quiet, and a solid zone of no net is paired as the check
//! pairs other copper of no net.

use pcb_geom::{ZoneFill, collect_copper, layer_mask, no_net_copper};
use serde_json::json;
use signex_types::pcb::{PadType, PcbBoard, Point, Zone};

use super::pours_tests::{hand_fill, pour, rect_piece};
use super::tests::{board, footprint, id, pad, track, via};
use super::*;

const RULE: i64 = 200_000;

/// A solid zone of `net` on `layer` over the rectangle `(x0, y0, x1, y1)`
/// mm.
pub(super) fn solid(n: u128, net: u32, layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(5000 + n), "net": net, "layer": layer, "fill_type": "solid",
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a solid zone")
}

/// Whether `item` is the solid zone `n`.
pub(super) fn is_solid(item: &ItemRef, n: u128) -> bool {
    matches!(item, ItemRef::Zone { zone, .. } if *zone == id(5000 + n))
}

/// The findings of `kind` that name the solid zone `n`.
pub(super) fn naming(report: &DrcReport, kind: ViolationKind, n: u128) -> Vec<&Violation> {
    report
        .violations
        .iter()
        .filter(|v| v.kind == kind && v.items.iter().any(|i| is_solid(i, n)))
        .collect()
}

pub(super) fn copper_findings(report: &DrcReport) -> usize {
    report.count(ViolationKind::Short) + report.count(ViolationKind::Clearance)
}

fn top() -> u32 {
    layer_mask(std::iter::once("TopCopper"))
}

fn bottom() -> u32 {
    layer_mask(std::iter::once("BottomCopper"))
}

pub(super) fn with_zones(mut b: PcbBoard, zones: Vec<Zone>) -> PcbBoard {
    b.zones = zones;
    b
}

#[test]
fn a_track_of_another_net_across_a_solid_zone_is_a_short() {
    let b = with_zones(
        board(
            vec![],
            vec![track(1, (-5.0, 0.0), (5.0, 0.0), 2, "TopCopper")],
            vec![],
        ),
        vec![solid(1, 1, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    let short = shorts[0];
    // Items in `ItemRef` order, a track before a zone; the nets follow them.
    assert_eq!(short.items[0], ItemRef::Track(id(2001)), "{short:?}");
    assert!(is_solid(&short.items[1], 1), "{short:?}");
    assert_eq!(short.nets, (2, 1));
    assert_eq!(short.layers, top());
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);
}

#[test]
fn a_track_of_another_net_closer_than_the_clearance_to_a_solid_zone_is_a_clearance_finding() {
    let near = |y: f64| {
        with_zones(
            board(
                vec![],
                vec![track(1, (-5.0, y), (5.0, y), 2, "TopCopper")],
                vec![],
            ),
            vec![solid(1, 1, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
        )
    };
    // The track's copper starts at 2.075 mm: 0.075 mm from the zone's edge.
    let report = run(&near(2.2), &DrcRules::new(RULE));
    let found = naming(&report, ViolationKind::Clearance, 1);
    assert_eq!(found.len(), 1, "{:?}", report.violations);
    let v = found[0];
    assert!(v.items.contains(&ItemRef::Track(id(2001))), "{v:?}");
    assert_eq!(v.required_nm, RULE);
    assert_eq!(v.measured_nm, 75_000, "{v:?}");
    assert_eq!(report.count(ViolationKind::Short), 0);

    // 0.275 mm off: over the rule, nothing to report.
    assert_eq!(copper_findings(&run(&near(2.4), &DrcRules::new(RULE))), 0);
}

#[test]
fn a_via_of_another_net_inside_a_solid_zone_is_a_short() {
    let b = with_zones(
        board(vec![], vec![], vec![via(1, (0.0, 0.0), 2)]),
        vec![solid(1, 1, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    assert!(shorts[0].items.contains(&ItemRef::Via(id(3001))));
    assert_eq!(shorts[0].layers, top());
}

#[test]
fn a_through_hole_pad_of_another_net_shorts_a_solid_zone_on_the_bottom_layer() {
    // A through-hole pad of net 2, listed on top only, reaches the bottom;
    // a surface pad of net 3 on top does not meet the bottom zone.
    let pads = vec![
        pad(1, (0.0, 0.0), 2, PadType::Thru, "TopCopper"),
        pad(2, (3.0, 0.0), 3, PadType::Smd, "TopCopper"),
    ];
    let b = with_zones(
        board(vec![footprint(1, pads)], vec![], vec![]),
        vec![solid(1, 1, "BottomCopper", (-5.0, -5.0, 5.0, 5.0))],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    let thru = ItemRef::Pad {
        footprint: id(1001),
        pad: id(1),
    };
    assert!(shorts[0].items.contains(&thru), "{:?}", shorts[0]);
    assert_eq!(shorts[0].layers, bottom());
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);
}

#[test]
fn copper_of_the_zones_own_net_inside_it_stays_quiet() {
    let pads = vec![pad(1, (3.0, 0.0), 1, PadType::Thru, "TopCopper")];
    let b = with_zones(
        board(
            vec![footprint(1, pads)],
            vec![track(1, (-6.0, 0.0), (3.0, 0.0), 1, "TopCopper")],
            vec![via(1, (-3.0, 0.0), 1)],
        ),
        vec![
            solid(1, 1, "TopCopper", (-5.0, -5.0, 5.0, 5.0)),
            solid(2, 1, "BottomCopper", (-5.0, -5.0, 5.0, 5.0)),
        ],
    );
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

#[test]
fn a_solid_zone_with_no_net_over_a_track_is_a_short() {
    let b = with_zones(
        board(
            vec![],
            vec![track(1, (-5.0, 0.0), (5.0, 0.0), 2, "TopCopper")],
            vec![],
        ),
        vec![solid(1, 0, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    assert_eq!(shorts[0].items[0], ItemRef::Track(id(2001)));
    assert_eq!(shorts[0].nets, (2, 0), "{:?}", shorts[0]);
}

/// Two pieces of copper of no net are never a pair (#2515), a solid zone
/// of no net included.
#[test]
fn a_solid_zone_with_no_net_over_a_track_of_no_net_is_no_finding() {
    let b = with_zones(
        board(
            vec![],
            vec![track(1, (-5.0, 0.0), (5.0, 0.0), 0, "TopCopper")],
            vec![],
        ),
        vec![solid(1, 0, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
    );
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

#[test]
fn two_solid_zones_of_different_nets_that_overlap_are_a_short() {
    let b = with_zones(
        board(vec![], vec![], vec![]),
        vec![
            solid(1, 1, "TopCopper", (0.0, 0.0, 4.0, 4.0)),
            solid(2, 2, "TopCopper", (3.0, 3.0, 6.0, 6.0)),
            // The same outline on the other layer meets neither.
            solid(3, 3, "BottomCopper", (3.0, 3.0, 6.0, 6.0)),
        ],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    assert!(shorts[0].items.iter().any(|i| is_solid(i, 2)), "{shorts:?}");
    assert_eq!(shorts[0].layers, top());
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);
}

#[test]
fn two_solid_zones_of_different_nets_closer_than_the_clearance_are_a_clearance_finding() {
    let b = with_zones(
        board(vec![], vec![], vec![]),
        vec![
            solid(1, 1, "TopCopper", (0.0, 0.0, 4.0, 4.0)),
            solid(2, 2, "TopCopper", (4.1, 0.0, 8.0, 4.0)),
        ],
    );
    let report = run(&b, &DrcRules::new(RULE));
    let found = naming(&report, ViolationKind::Clearance, 1);
    assert_eq!(found.len(), 1, "{:?}", report.violations);
    assert!(found[0].items.iter().any(|i| is_solid(i, 2)));
    assert_eq!(found[0].measured_nm, 100_000, "{:?}", found[0]);
    assert_eq!(found[0].required_nm, RULE);
}

#[test]
fn two_overlapping_solid_zones_of_one_net_stay_quiet() {
    let b = with_zones(
        board(vec![], vec![], vec![]),
        vec![
            solid(1, 1, "TopCopper", (0.0, 0.0, 4.0, 4.0)),
            solid(2, 1, "TopCopper", (3.0, 3.0, 6.0, 6.0)),
        ],
    );
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

#[test]
fn copper_of_another_net_inside_a_hole_of_a_solid_zone_is_no_finding() {
    let mut zone = solid(1, 1, "TopCopper", (-5.0, -5.0, 5.0, 5.0));
    zone.holes = vec![vec![
        Point::new(-1.0, -1.0),
        Point::new(1.0, -1.0),
        Point::new(1.0, 1.0),
        Point::new(-1.0, 1.0),
    ]];
    // The via's ring (0.3 mm) is 0.7 mm inside the hole's edge.
    let b = with_zones(
        board(vec![], vec![], vec![via(1, (0.0, 0.0), 2)]),
        vec![zone],
    );
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

/// The solid zone check of `board` with the pours' copper taken from
/// `fills`, drawn by hand as a fill fault would leave them.
fn check_with_fills(board: &PcbBoard, fills: &[ZoneFill]) -> Vec<Violation> {
    let (items, no_net) = (collect_copper(board), no_net_copper(board));
    let rules = DrcRules::new(RULE);
    solid_zones::violations(board, &rules, fills, &items, &no_net, &OneWorker).violations
}

fn is_pour(item: &ItemRef, n: u128) -> bool {
    matches!(item, ItemRef::Zone { zone, .. } if *zone == id(4000 + n))
}

/// A solid zone of `solid_net` over (4.5, 0)..(8, 4) mm and a net-1 pour
/// with a 0.5 mm clearance over (0, 0)..(10, 10) mm, both on top.
fn solid_and_pour(solid_net: u32) -> PcbBoard {
    with_zones(
        board(vec![], vec![], vec![]),
        vec![
            solid(1, solid_net, "TopCopper", (4.5, 0.0, 8.0, 4.0)),
            pour(1, 1, "TopCopper", (0.0, 0.0, 10.0, 10.0), 0.5),
        ],
    )
}

#[test]
fn a_pour_fill_over_a_solid_zone_of_another_net_is_a_short() {
    let b = solid_and_pour(2);
    let over = hand_fill(&b, 1, vec![rect_piece((0.0, 0.0, 10.0, 10.0))]);
    let found = check_with_fills(&b, &[over]);
    assert_eq!(found.len(), 1, "{found:?}");
    let v = &found[0];
    assert_eq!(v.kind, ViolationKind::Short);
    assert!(v.items.iter().any(|i| is_solid(i, 1)), "{v:?}");
    assert!(v.items.iter().any(|i| is_pour(i, 1)), "{v:?}");
    assert_eq!(v.layers, top());
}

#[test]
fn a_pour_fill_closer_than_its_clearance_to_a_solid_zone_is_a_clearance_finding() {
    let b = solid_and_pour(2);
    // The fill stops 0.2 mm short of the solid zone; the pour keeps 0.5.
    let close = hand_fill(&b, 1, vec![rect_piece((0.0, 0.0, 4.3, 10.0))]);
    let found = check_with_fills(&b, &[close]);
    assert_eq!(found.len(), 1, "{found:?}");
    let v = &found[0];
    assert_eq!(v.kind, ViolationKind::Clearance);
    assert_eq!(v.required_nm, 500_000);
    assert_eq!(v.measured_nm, 200_000, "{v:?}");
}

#[test]
fn a_pour_fill_over_a_solid_zone_of_its_own_net_stays_quiet() {
    let b = solid_and_pour(1);
    let over = hand_fill(&b, 1, vec![rect_piece((0.0, 0.0, 10.0, 10.0))]);
    assert!(check_with_fills(&b, &[over]).is_empty());
}

/// A pour of no net keeps clear of every solid zone, one of no net too, as
/// it keeps clear of all other copper.
#[test]
fn a_pour_fill_of_no_net_over_a_solid_zone_of_no_net_is_a_short() {
    let b = with_zones(
        board(vec![], vec![], vec![]),
        vec![
            solid(1, 0, "TopCopper", (4.5, 0.0, 8.0, 4.0)),
            pour(1, 0, "TopCopper", (0.0, 0.0, 10.0, 10.0), 0.5),
        ],
    );
    let over = hand_fill(&b, 1, vec![rect_piece((0.0, 0.0, 10.0, 10.0))]);
    let found = check_with_fills(&b, &[over]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, ViolationKind::Short);
    assert!(
        found[0].items.iter().any(|i| is_pour(i, 1)),
        "{:?}",
        found[0]
    );
}

/// The fill clears a solid zone of another net by the pour's clearance, so
/// the board as filled has nothing to report.
#[test]
fn a_pour_filled_round_a_solid_zone_of_another_net_is_clean() {
    let report = run(&solid_and_pour(2), &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}
