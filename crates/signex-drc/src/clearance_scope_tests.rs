//! #4325: what a written clearance rule applies to (the Rules tab's count,
//! `rules_get`'s `scope_objects`, and the objects Show selects, all read
//! `DrcRules::scope_items`) holds every item the clearance check measures
//! under it: a solid zone too, with no object pair. A rule with an object
//! pair lists no zone, as the check holds a zone to no such rule.

use pcb_geom::ItemRef;
use signex_types::pcb::{NetDef, PcbBoard};
use signex_types::violation::Severity;

use super::solid_zone_tests::{is_solid, solid, with_zones};
use super::tests::{board, track};
use super::*;

/// Net GND (1) has only a solid zone, 5 x 5 mm on top; a track of net SIG
/// (2) runs 0.3 mm above it.
fn gnd_zone_board() -> PcbBoard {
    let sig = track(1, (0.0, 5.425), (5.0, 5.425), 2, "TopCopper");
    let zone = solid(1, 1, "TopCopper", (0.0, 0.0, 5.0, 5.0));
    let mut b = with_zones(board(vec![], vec![sig], vec![]), vec![zone]);
    b.nets = [(1, "GND"), (2, "SIG")]
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .to_vec();
    b
}

/// A clearance rule `name` for GND, 0.8 mm, with object `pair`.
fn gnd_rule(name: &str, pair: Option<[CopperObject; 2]>) -> UserRule {
    UserRule {
        name: name.into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Net("GND".into()),
        layers: None,
        pair,
        limits: vec![Limit::MinClearance(800_000)],
    }
}

#[test]
fn a_clearance_rule_applies_to_the_solid_zone_it_measures() {
    let b = gnd_zone_board();
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], vec![gnd_rule("gnd", None)]);
    let report = run(&b, &rules);
    let named: Vec<&Violation> = (report.violations.iter())
        .filter(|v| v.rule.as_deref() == Some("user::gnd"))
        .collect();
    assert_eq!(named.len(), 1, "{:?}", report.violations);
    assert!(named[0].items.iter().any(|i| is_solid(i, 1)), "{named:?}");
    let scope = rules.scope_items(&b, "gnd").expect("the rule");
    assert_eq!(scope.len(), 1, "{scope:?}");
    assert!(is_solid(&scope[0], 1), "{scope:?}");
}

/// A rule with an object pair holds tracks (or pads, vias) only: the zone
/// is none of them, in the check and in the count.
#[test]
fn a_clearance_rule_with_an_object_pair_lists_no_zone() {
    let b = gnd_zone_board();
    let pair = Some([CopperObject::Track, CopperObject::Track]);
    let rules = DrcRules::new(200_000).with_user_rules(&b, &[], vec![gnd_rule("tracks", pair)]);
    let report = run(&b, &rules);
    assert!(
        !(report.violations.iter()).any(|v| v.rule.as_deref() == Some("user::tracks")),
        "{:?}",
        report.violations
    );
    let scope: Vec<ItemRef> = rules.scope_items(&b, "tracks").expect("the rule");
    assert!(scope.is_empty(), "{scope:?}");
}
