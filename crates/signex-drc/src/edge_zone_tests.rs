//! #4257: the board-edge clearance check measures the copper of solid zones
//! and of pour fills against the board outline, one finding per zone at its
//! closest point, as it measures a track.

use pcb_geom::{ItemRef, PickKind, layer_mask};
use signex_types::pcb::{PadType, PcbBoard, Point, Zone};
use signex_types::violation::Severity;

use super::drawn_copper_tests::string;
use super::footprint_copper_tests::{copper, part};
use super::pours_tests::pour;
use super::solid_zone_tests::{solid, with_zones};
use super::tests::{board, id, pad, track};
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

/// #4299: a pour fills kept the edge clearance of its rule, so one drawn
/// past the board or near its edge is no finding: its fill stops at the
/// rule's distance, which the check measures.
#[test]
fn a_pour_fill_is_measured_as_it_is_filled() {
    for rect in [
        (-1.0, -1.0, 21.0, 21.0),
        (0.1, 1.0, 19.0, 19.0),
        (0.3, 0.3, 19.7, 19.7),
    ] {
        let b = square(vec![pour(1, 1, "TopCopper", rect, 0.2)]);
        assert_eq!(edge_findings(&b), vec![], "{rect:?}");
        let rules = DrcRules::new(200_000).with_user_rules(
            &b,
            &[],
            vec![edge_rule(NetScope::Board, LIMIT)],
        );
        let fills = pcb_geom::zone_fills_keeping_edges(&b, &rules.pour_edge_gaps(&b));
        let fill = fills.of(0).expect("the pour fills");
        let points = (fill.pieces.iter()).flat_map(|piece| piece.outer.iter());
        let nearest = points
            .map(|p| p.x.min(p.y).min(20_000_000 - p.x).min(20_000_000 - p.y))
            .min()
            .expect("copper");
        assert!(nearest >= LIMIT, "{rect:?}: {nearest} nm from the edge");
    }
}

/// A pour fill that does come too near the edge is still a finding: the
/// fills of the pours above made without the gap, as before #4299, are
/// measured at 0 (over the outline) and 0.1 mm, one finding per pour.
#[test]
fn a_pour_fill_that_breaches_the_edge_is_still_a_finding() {
    for (rect, measured) in [
        ((-1.0, -1.0, 21.0, 21.0), 0),
        ((0.1, 1.0, 19.0, 19.0), 100_000),
    ] {
        let b = square(vec![pour(1, 1, "TopCopper", rect, 0.2)]);
        let rules = DrcRules::new(200_000).with_user_rules(
            &b,
            &[],
            vec![edge_rule(NetScope::Board, LIMIT)],
        );
        let gapless = pcb_geom::zone_fills(&b);
        let pours = super::pours::PourCopper::new(&b, gapless.iter(), &OneWorker);
        let zones = super::edge::Zones {
            solids: &[],
            pours: &pours,
        };
        let found = super::edge::violations(&b, &rules, &[], &[], &zones, &OneWorker)
            .expect("the outline converts");
        assert_eq!(found.len(), 1, "{rect:?}: {found:?}");
        assert_eq!(zone_of(&found[0]), (id(4001), PickKind::Polygons));
        assert_eq!(
            (found[0].measured_nm, found[0].required_nm),
            (measured, LIMIT)
        );
    }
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

/// #4314: what the Rules tab says an edge rule applies to is what the check
/// finds when all of it is too near: a pour, a solid zone, a string on
/// copper, a track of no net and a footprint's copper drawing, beside a
/// track and a pad of a net. A rule of one layer applies to that layer's.
/// The pour is the one the check does not find: it fills kept the rule's
/// clearance (#4299).
#[test]
fn an_edge_rule_applies_to_every_object_the_check_measures() {
    let mut b = square(vec![
        pour(1, 1, "TopCopper", (0.1, 8.0, 8.0, 12.0), 0.2),
        solid(1, 2, "BottomCopper", (0.1, 1.0, 8.0, 5.0)),
    ]);
    b.segments = vec![
        track(1, (0.225, 14.0), (0.225, 15.0), 1, "TopCopper"),
        track(2, (0.225, 17.0), (0.225, 18.0), 0, "TopCopper"),
    ];
    b.texts = vec![string("TopCopper", 0.0)];
    b.footprints = vec![part(
        1,
        vec![pad(11, (19.3, 10.0), 1, PadType::Smd, "TopCopper")],
        vec![copper("line", (19.3, 10.0), (19.7, 10.0))],
    )];
    let bottom = UserRule {
        name: "bottom".into(),
        layers: Some(layer_mask(std::iter::once("BottomCopper"))),
        ..edge_rule(NetScope::Board, LIMIT)
    };
    let written = vec![edge_rule(NetScope::Board, LIMIT), bottom];
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], written);
    let found = edge_items(&b, &rules);
    assert_eq!(found.len(), 6, "{found:?}");
    let pour = ItemRef::Zone {
        zone: id(4001),
        kind: PickKind::Polygons,
    };
    assert!(!found.contains(&pour), "the pour keeps clear: {found:?}");
    let mut applies = found.clone();
    applies.push(pour);
    applies.sort_unstable();
    assert_eq!(rules.scope_items(&b, "edge"), Some(applies));
    let of_bottom = rules.scope_items(&b, "bottom").expect("the rule");
    assert!(
        matches!(of_bottom[..], [ItemRef::Zone { zone, .. }] if zone == id(5001)),
        "{of_bottom:?}"
    );
}

/// The items `b`'s edge findings name, in order.
fn edge_items(b: &PcbBoard, rules: &DrcRules) -> Vec<ItemRef> {
    let mut items: Vec<ItemRef> = (of_edge(run(b, rules)).iter())
        .map(|v| v.items[0])
        .collect();
    items.sort_unstable();
    items
}

/// The issue's board: the rule is scoped to a net that has only a pour. A
/// zone of another net, a keepout, and a pour with no fill are left out, and
/// so is every zone under a rule of another kind.
#[test]
fn an_edge_rule_of_a_net_applies_to_the_filled_pours_of_that_net() {
    let area = |n, net, y| pour(n, net, "TopCopper", (0.1, y, 8.0, y + 3.0), 0.2);
    let mut shelved = area(2, 1, 4.5);
    let mut unfilled = area(3, 1, 8.0);
    let mut keepout = area(4, 1, 11.5);
    shelved.shelved = true;
    unfilled.unfilled = true;
    keepout.fill_type = "keepout".into();
    let others = [shelved, unfilled, keepout, area(5, 2, 15.0)];
    let mut b = square([area(1, 1, 1.0)].into_iter().chain(others).collect());
    b.nets = [(1, "GND"), (2, "VCC")]
        .map(|(number, name)| signex_types::pcb::NetDef {
            number,
            name: name.into(),
        })
        .to_vec();
    let gnd = || NetScope::Net("GND".into());
    let width = UserRule {
        name: "width".into(),
        limits: vec![Limit::MinTrackWidth(LIMIT)],
        ..edge_rule(gnd(), LIMIT)
    };
    let written = vec![edge_rule(gnd(), LIMIT), width];
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], written);
    let pour = ItemRef::Zone {
        zone: id(4001),
        kind: PickKind::Polygons,
    };
    // #4299: the GND pour fills kept the rule's clearance, the VCC pour
    // none, so neither is a finding.
    assert_eq!(edge_items(&b, &rules), Vec::<ItemRef>::new());
    let top = layer_mask(std::iter::once("TopCopper"));
    let gaps = rules.pour_edge_gaps(&b);
    assert_eq!((gaps.of(1, top), gaps.of(2, top)), (LIMIT, 0));
    assert_eq!(rules.scope_items(&b, "edge"), Some(vec![pour]));
    assert_eq!(rules.scope_items(&b, "width"), Some(vec![]));
}

/// A pour of net 1 with its own edge clearance `own` mm (#4380).
fn own_pour(rect: (f64, f64, f64, f64), own: f64) -> Zone {
    let mut zone = pour(1, 1, "TopCopper", rect, 0.2);
    zone.edge_clearance = Some(own);
    zone
}

/// The edge findings of the gapless fills of `b` (as before #4299) under
/// `rules`: copper a pour's fill would not hold, measured as if it did.
/// Every fill keeps a pour's own edge clearance (#4380), so the pours are
/// filled with it cleared; the check still reads it from `b`.
fn gapless_findings(b: &PcbBoard, rules: &DrcRules) -> Vec<Violation> {
    let mut no_own = b.clone();
    for zone in &mut no_own.zones {
        zone.edge_clearance = None;
    }
    let gapless = pcb_geom::zone_fills(&no_own);
    let pours = super::pours::PourCopper::new(b, gapless.iter(), &OneWorker);
    let zones = super::edge::Zones {
        solids: &[],
        pours: &pours,
    };
    super::edge::violations(b, rules, &[], &[], &zones, &OneWorker).expect("the outline converts")
}

/// Maintainer decision of 2026-12-28 (#4380): a track is held to the edge
/// rule, not to a pour's own edge clearance: a track 0.5 mm from the edge
/// passes the 0.3 mm rule beside a pour that keeps 1 mm.
#[test]
fn a_track_is_held_to_the_rule_not_to_a_pours_own_edge_clearance() {
    let mut b = square(vec![own_pour((0.0, 0.0, 20.0, 20.0), 1.0)]);
    // 0.25 mm wide, so its copper starts at x = 0.5 mm.
    b.segments = vec![track(1, (0.625, 5.0), (0.625, 15.0), 1, "TopCopper")];
    assert_eq!(edge_findings(&b), vec![]);
    b.segments = vec![track(1, (0.225, 5.0), (0.225, 15.0), 1, "TopCopper")];
    let found = edge_findings(&b);
    assert_eq!(found.len(), 1, "the rule still holds the track: {found:?}");
    assert_eq!(found[0].required_nm, LIMIT);
}

/// A pour piece inside its own band is a finding at its own value, wider
/// than the rule or with no edge rule at all, naming no written rule; one
/// narrower than the rule is held to its own value only.
#[test]
fn a_pour_piece_inside_its_own_band_is_a_finding() {
    let b = square(vec![own_pour((0.5, 1.0, 19.0, 19.0), 1.0)]);
    let ruled =
        DrcRules::new(200_000).with_user_rules(&b, &[], vec![edge_rule(NetScope::Board, LIMIT)]);
    for rules in [ruled, DrcRules::new(200_000)] {
        let found = gapless_findings(&b, &rules);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(zone_of(&found[0]), (id(4001), PickKind::Polygons));
        assert_eq!(
            (found[0].measured_nm, found[0].required_nm),
            (500_000, 1_000_000)
        );
        assert_eq!(found[0].rule, None, "its own value, not a written rule");
    }

    let narrow = square(vec![own_pour((0.2, 1.0, 19.0, 19.0), 0.1)]);
    let rules = DrcRules::new(200_000).with_user_rules(
        &narrow,
        &[],
        vec![edge_rule(NetScope::Board, LIMIT)],
    );
    assert_eq!(
        gapless_findings(&narrow, &rules),
        vec![],
        "0.2 mm keeps its 0.1 mm"
    );
    let zero = square(vec![own_pour((-1.0, -1.0, 21.0, 21.0), 0.0)]);
    let rules =
        DrcRules::new(200_000).with_user_rules(&zero, &[], vec![edge_rule(NetScope::Board, LIMIT)]);
    assert_eq!(gapless_findings(&zero, &rules), vec![], "0 keeps no gap");
}

/// Review of #4389: the rule's scope lists what the rule is checked
/// against, so a pour held to its own value is not in it.
#[test]
fn an_edge_rule_does_not_apply_to_a_pour_with_its_own_edge_clearance() {
    let rect = (0.1, 1.0, 19.0, 19.0);
    let scope = |zone: Zone| {
        let b = square(vec![zone]);
        DrcRules::new(200_000)
            .with_user_rules(&b, &[], vec![edge_rule(NetScope::Board, LIMIT)])
            .scope_items(&b, "edge")
    };
    let listed = ItemRef::Zone {
        zone: id(4001),
        kind: PickKind::Polygons,
    };
    let plain = pour(1, 1, "TopCopper", rect, 0.2);
    assert_eq!(scope(plain), Some(vec![listed]), "control: no own value");
    for own in [0.0, 0.1, 1.0] {
        assert_eq!(scope(own_pour(rect, own)), Some(vec![]), "own {own}");
    }
}

/// A whole run fills the pour with its own value, so the check finds
/// nothing, with or without an edge rule.
#[test]
fn a_pour_filled_with_its_own_edge_clearance_is_no_finding() {
    let b = square(vec![own_pour((-1.0, -1.0, 21.0, 21.0), 1.0)]);
    assert_eq!(edge_findings(&b), vec![]);
    assert_eq!(of_edge(run(&b, &DrcRules::new(200_000))), vec![]);
}
