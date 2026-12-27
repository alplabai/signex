//! #4155: the clearance a solid zone is held to comes from the copper rules
//! (net classes and written rules), a teardrop is solid copper too, and a
//! solid zone whose outline does not convert is listed as not checked.

use serde_json::json;
use signex_types::net_class::NetClass;
use signex_types::pcb::{NetDef, PadType, PcbBoard, Zone};
use signex_types::violation::Severity;

use super::solid_zone_tests::{copper_findings, is_solid, naming, solid, with_zones};
use super::tests::{board, footprint, id, pad, track};
use super::*;

const RULE: i64 = 200_000;

/// Nets 1 `GND` and 2 `SIG`: a GND solid zone over (-2, -2)..(2, 2) mm on
/// top, and a SIG track along y = 2.4 mm, its copper 0.275 mm off the zone.
fn zone_and_track() -> PcbBoard {
    let mut b = with_zones(
        board(
            vec![],
            vec![track(1, (-5.0, 2.4), (5.0, 2.4), 2, "TopCopper")],
            vec![],
        ),
        vec![solid(1, 1, "TopCopper", (-2.0, -2.0, 2.0, 2.0))],
    );
    b.nets = [(1, "GND"), (2, "SIG")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    b
}

#[test]
fn a_net_class_raising_one_net_sets_the_gap_a_solid_zone_needs() {
    let b = zone_and_track();
    assert_eq!(copper_findings(&run(&b, &DrcRules::new(RULE))), 0);
    let mut wide = NetClass::named("WIDE");
    wide.patterns = vec!["SIG".into()];
    wide.clearance = 0.3;
    let mut rules = DrcRules::for_board(&b, &[wide]).unwrap();
    rules.clearance = RULE;
    let report = run(&b, &rules);
    let found = naming(&report, ViolationKind::Clearance, 1);
    assert_eq!(found.len(), 1, "{:?}", report.violations);
    assert_eq!(found[0].required_nm, 300_000);
    assert_eq!(found[0].measured_nm, 275_000);
    assert_eq!(found[0].rule, None);
}

#[test]
fn a_written_rule_raising_one_net_sets_the_gap_a_solid_zone_needs_and_is_named() {
    let b = zone_and_track();
    let wide = UserRule {
        name: "sig_wide".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Net("SIG".into()),
        layers: None,
        pair: None,
        limits: vec![Limit::MinClearance(300_000)],
    };
    let rules = DrcRules::new(RULE).with_user_rules(&b, &[], vec![wide]);
    let report = run(&b, &rules);
    let found = naming(&report, ViolationKind::Clearance, 1);
    assert_eq!(found.len(), 1, "{:?}", report.violations);
    assert_eq!(found[0].required_nm, 300_000);
    assert_eq!(found[0].rule.as_deref(), Some("user::sig_wide"));
}

/// A teardrop of net 1 where its track leaves its pad: (0.4, ±0.5) on the
/// pad to (1.5, ±0.125) on the track.
fn teardrop(n: u128) -> Zone {
    serde_json::from_value(json!({
        "uuid": id(5000 + n), "net": 1, "layer": "TopCopper", "fill_type": "teardrop",
        "outline": [{"x": 0.4, "y": -0.5}, {"x": 1.5, "y": -0.125},
                    {"x": 1.5, "y": 0.125}, {"x": 0.4, "y": 0.5}],
    }))
    .expect("a teardrop")
}

/// A net-1 pad at the origin with a net-1 track out of it along +x, its
/// teardrop, and the pads `more`.
fn teardropped(more: Vec<signex_types::pcb::Pad>) -> PcbBoard {
    let mut pads = vec![pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper")];
    pads.extend(more);
    with_zones(
        board(
            vec![footprint(1, pads)],
            vec![track(1, (0.0, 0.0), (5.0, 0.0), 1, "TopCopper")],
            vec![],
        ),
        vec![teardrop(1)],
    )
}

#[test]
fn a_teardrop_over_its_own_pad_and_track_stays_quiet() {
    let report = run(&teardropped(vec![]), &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

#[test]
fn a_teardrop_near_another_nets_pad_is_a_clearance_finding() {
    // A net-2 pad over (0.5, 0.6)..(1.5, 1.6): its corner (0.5, 0.6) is
    // about 0.127 mm from the teardrop's edge.
    let other = pad(2, (1.0, 1.1), 2, PadType::Smd, "TopCopper");
    let report = run(&teardropped(vec![other]), &DrcRules::new(RULE));
    assert!(naming(&report, ViolationKind::Short, 1).is_empty());
    let found = naming(&report, ViolationKind::Clearance, 1);
    assert_eq!(found.len(), 1, "{:?}", report.violations);
    let pad2 = ItemRef::Pad {
        footprint: id(1001),
        pad: id(2),
    };
    assert!(found[0].items.contains(&pad2), "{:?}", found[0]);
    assert!(found[0].measured_nm < RULE, "{:?}", found[0]);
}

/// A Solid Region the board index refuses and a teardrop it does not index,
/// each with a corner beyond 1 km: each is listed among the items not
/// checked, once.
#[test]
fn a_solid_zone_whose_outline_does_not_convert_is_listed_as_not_checked_once() {
    let far = |n: u128, fill: &str| -> Zone {
        serde_json::from_value(json!({
            "uuid": id(5000 + n), "net": 1, "layer": "TopCopper", "fill_type": fill,
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0},
                        {"x": 2_000_000.0, "y": 9.0}],
        }))
        .expect("a zone")
    };
    let b = with_zones(
        board(vec![], vec![], vec![]),
        vec![far(1, "solid"), far(2, "teardrop")],
    );
    let report = run(&b, &DrcRules::new(RULE));
    for n in [1, 2] {
        let listed = report.skipped.iter().filter(|s| is_solid(&s.item, n));
        assert_eq!(listed.count(), 1, "zone {n}: {:?}", report.skipped);
    }
    assert!(!report.is_clean());
}
