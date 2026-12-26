//! #4257: the board-edge clearance check measures the copper of solid zones
//! and of pour fills against the board outline, one finding per zone at its
//! closest point, as it measures a track.

use pcb_geom::{ItemRef, PickKind};
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::violation::Severity;

use super::pours_tests::pour;
use super::solid_zone_tests::{solid, with_zones};
use super::tests::{board, id, track};
use super::*;

const LIMIT: i64 = 300_000;

/// A 20 mm square board holding `zones`.
fn square(zones: Vec<Zone>) -> PcbBoard {
    let mut b = with_zones(board(vec![], vec![], vec![]), zones);
    b.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        Point::new(20.0, 20.0),
        Point::new(0.0, 20.0),
    ];
    b
}

fn edge_rule(nets: NetScope, nm: i64) -> UserRule {
    UserRule {
        name: "edge".into(),
        severity: Severity::Error,
        message: None,
        nets,
        layers: None,
        pair: None,
        limits: vec![Limit::MinEdgeClearance(nm)],
    }
}

/// The edge findings of `b` under `on edge require clearance >= 0.3mm`.
fn edge_findings(b: &PcbBoard) -> Vec<Violation> {
    let rules =
        DrcRules::new(200_000).with_user_rules(b, &[], vec![edge_rule(NetScope::Board, LIMIT)]);
    of_edge(run(b, &rules))
}

fn of_edge(report: DrcReport) -> Vec<Violation> {
    (report.violations.into_iter())
        .filter(|v| v.kind == ViolationKind::EdgeClearance)
        .collect()
}

fn zone_of(v: &Violation) -> (uuid::Uuid, PickKind) {
    match v.items[..] {
        [ItemRef::Zone { zone, kind }] => (zone, kind),
        _ => panic!("one zone expected: {v:?}"),
    }
}

/// The issue's steps: a track 0.1 mm from the outline, then a Fill there.
#[test]
fn a_solid_zone_too_near_the_outline_is_one_finding_like_a_track() {
    let mut with_track = square(vec![]);
    // 0.25 mm wide, so its copper starts at x = 0.1 mm.
    with_track.segments = vec![track(1, (0.225, 5.0), (0.225, 15.0), 1, "TopCopper")];
    let found = edge_findings(&with_track);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 100_000);

    for net in [1, 0] {
        let b = square(vec![solid(1, net, "TopCopper", (0.1, 5.0, 8.0, 15.0))]);
        let found = edge_findings(&b);
        assert_eq!(found.len(), 1, "net {net}: {found:?}");
        let v = &found[0];
        assert_eq!(zone_of(v).0, id(5001));
        assert_eq!((v.measured_nm, v.required_nm), (100_000, LIMIT));
        assert_eq!(v.nets, (net, net));
        assert_eq!(v.at.x, 50_000, "midway between edge and copper: {v:?}");
        assert!(v.rule.is_some());
    }
}

#[test]
fn a_solid_zone_at_the_limit_or_farther_is_no_finding() {
    let b = square(vec![solid(1, 1, "TopCopper", (0.3, 0.3, 19.7, 19.7))]);
    assert_eq!(edge_findings(&b), vec![]);
}

/// The nearest of the four sides is the one reported.
#[test]
fn a_solid_zone_near_two_sides_is_one_finding_at_the_nearer() {
    let b = square(vec![solid(1, 1, "BottomCopper", (0.2, 0.1, 8.0, 8.0))]);
    let found = edge_findings(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 100_000);
    assert_eq!(found[0].at.y, 50_000, "{found:?}");
}

/// Copper over the outline is at 0 mm, also when the side it covers lies
/// wholly inside the zone and meets none of its edges.
#[test]
fn a_solid_zone_over_the_outline_is_at_no_distance() {
    for rect in [(-1.0, 5.0, 8.0, 15.0), (-1.0, -1.0, 21.0, 21.0)] {
        let found = edge_findings(&square(vec![solid(1, 1, "TopCopper", rect)]));
        assert_eq!(found.len(), 1, "{rect:?}: {found:?}");
        assert_eq!(found[0].measured_nm, 0, "{rect:?}");
    }
}

/// A pour is cut at the outline but not pulled back from it, so one drawn
/// past the board reaches the edge; one drawn inside keeps its distance.
#[test]
fn a_pour_fill_is_measured_as_it_is_filled() {
    let over = square(vec![pour(1, 1, "TopCopper", (-1.0, -1.0, 21.0, 21.0), 0.2)]);
    let found = edge_findings(&over);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(zone_of(&found[0]), (id(4001), PickKind::Polygons));
    assert_eq!(found[0].measured_nm, 0);

    let near = square(vec![pour(1, 1, "TopCopper", (0.1, 1.0, 19.0, 19.0), 0.2)]);
    let found = edge_findings(&near);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 100_000);

    let clear = square(vec![pour(1, 1, "TopCopper", (0.3, 0.3, 19.7, 19.7), 0.2)]);
    assert_eq!(edge_findings(&clear), vec![]);
}

/// Each zone is held to the rule of its own net, not to the widest one.
#[test]
fn a_zone_is_held_to_the_rule_of_its_net() {
    let mut b = square(vec![
        solid(1, 1, "TopCopper", (0.5, 1.0, 8.0, 8.0)),
        solid(2, 2, "TopCopper", (0.5, 11.0, 8.0, 18.0)),
    ]);
    b.nets = [(1, "A"), (2, "B")]
        .map(|(number, name)| signex_types::pcb::NetDef {
            number,
            name: name.into(),
        })
        .to_vec();
    let written = vec![edge_rule(NetScope::Net("B".into()), 1_000_000)];
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], written);
    let found = of_edge(run(&b, &rules));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(zone_of(&found[0]).0, id(5002));
    assert_eq!(found[0].required_nm, 1_000_000);
}

/// Without an edge rule no zone is a finding, however near it comes.
#[test]
fn no_edge_rule_measures_no_zone() {
    let b = square(vec![solid(1, 1, "TopCopper", (0.0, 0.0, 20.0, 20.0))]);
    assert_eq!(of_edge(run(&b, &DrcRules::new(200_000))), vec![]);
}
