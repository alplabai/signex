//! #4388: a written `matched_length` rule's skew holds a length group that
//! sets none of its own. The rule takes part only when its scope covers
//! every member net the board has; among those, the usual precedence. The
//! group's own skew wins over any rule, and the finding names its source.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::I18n;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::violation::Severity;

use super::tests::{group, with_groups};
use super::{AppliedSkew, SkewSource, applied_skew};
use crate::findings::check_report;
use crate::{DrcRules, Limit, NetScope, UserRule, Violation, ViolationKind, run};

/// Class `DDR` holds A and B.
fn classes() -> Vec<NetClass> {
    let mut ddr = NetClass::named("DDR");
    ddr.nets = vec!["A".into(), "B".into()];
    vec![ddr]
}

fn skew_rule(name: &str, nets: NetScope, skew_mm: f64) -> UserRule {
    UserRule {
        name: name.into(),
        severity: Severity::Error,
        message: None,
        nets,
        layers: None,
        pair: None,
        limits: vec![Limit::MaxMatchedLengthSkew((skew_mm * 1e6).round() as i64)],
    }
}

fn rules_for(b: &PcbBoard, written: Vec<UserRule>) -> DrcRules {
    DrcRules::new(200_000).with_user_rules(b, &classes(), written)
}

/// The skew findings of a full run of `b` under `written`.
fn skew_findings(b: &PcbBoard, written: Vec<UserRule>) -> Vec<Violation> {
    (run(b, &rules_for(b, written)).violations.into_iter())
        .filter(|v| v.kind == ViolationKind::MatchedLengthSkew)
        .collect()
}

/// The skew findings' messages as the check report words them.
fn skew_messages(b: &PcbBoard, written: Vec<UserRule>) -> Vec<String> {
    let report = run(b, &rules_for(b, written));
    let check = check_report(
        &report,
        b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    (check.findings.into_iter())
        .filter(|f| f.message.starts_with("length group DDR spreads"))
        .map(|f| f.message)
        .collect()
}

/// A, B 0.343 mm apart in a group of A and B with no skew of its own.
fn spread_board(skew_mm: Option<f64>) -> PcbBoard {
    with_groups(10.0, 10.343, vec![group(&["A", "B"], 10.0, 1.0, skew_mm)])
}

#[test]
fn a_class_rule_holds_a_group_without_a_skew_and_names_itself() {
    let b = spread_board(None);
    let written = || vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    let found = skew_findings(&b, written());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].required_nm, 250_000);
    assert_eq!(found[0].measured_nm, 343_000);
    assert_eq!(found[0].rule.as_deref(), Some("user::ddr_skew"));
    assert_eq!(
        skew_messages(&b, written()),
        [
            "length group DDR spreads 0.343 mm from B (10.343 mm) to A (10 mm), needs at most 0.25 mm (rule ddr_skew)"
        ]
    );
}

#[test]
fn a_rule_that_misses_a_member_net_holds_no_group() {
    let b = spread_board(None);
    // Each scope covers A, and only A: not vacuous, and not the group.
    for scope in [NetScope::Pattern("A".into()), NetScope::Net("A".into())] {
        let written = || vec![skew_rule("a_only", scope.clone(), 0.25)];
        let rules = rules_for(&b, written());
        assert!(rules.user[0].covers_net(1), "{scope:?} covers A");
        assert!(!rules.user[0].covers_net(2), "{scope:?} misses B");
        assert!(skew_findings(&b, written()).is_empty(), "{scope:?}");
    }
}

/// The Messages line names the rule once, as the skew's source.
#[test]
fn a_rule_held_skew_line_names_its_rule_once() {
    let b = spread_board(None);
    let written = vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    let found = skew_findings(&b, written);
    let line = crate::findings::messages_line(&found[0], Some(&b), &BTreeMap::new());
    assert!(
        line.starts_with(
            "DRC: length group DDR spreads 0.343 mm from B (10.343 mm) to A (10 mm), \
             needs at most 0.25 mm (rule ddr_skew) at ("
        ),
        "{line}"
    );
    assert!(!line.contains("user::"), "{line}");
}

#[test]
fn a_member_the_board_does_not_have_does_not_stop_the_rule() {
    let b = with_groups(
        10.0,
        10.343,
        vec![group(&["A", "B", "GONE"], 10.0, 1.0, None)],
    );
    let written = vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    let found = skew_findings(&b, written);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].rule.as_deref(), Some("user::ddr_skew"));
}

#[test]
fn the_groups_own_skew_wins_over_a_rule() {
    // Looser group skew: the stricter rule is not read.
    let b = spread_board(Some(0.5));
    let strict = || vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    assert!(skew_findings(&b, strict()).is_empty());

    // Stricter group skew: the looser rule is not read either.
    let b = spread_board(Some(0.25));
    let loose = || vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 1.0)];
    let found = skew_findings(&b, loose());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].required_nm, 250_000);
    assert_eq!(found[0].rule, None);
    assert_eq!(
        skew_messages(&b, loose()),
        [
            "length group DDR spreads 0.343 mm from B (10.343 mm) to A (10 mm), needs at most 0.25 mm (group skew)"
        ]
    );
}

#[test]
fn a_group_with_no_skew_and_no_skew_rule_checks_no_spread() {
    let b = spread_board(None);
    let other = vec![UserRule {
        limits: vec![Limit::MinClearance(100_000)],
        ..skew_rule("gap", NetScope::Class("DDR".into()), 0.0)
    }];
    assert!(skew_findings(&b, other).is_empty());
    assert!(skew_findings(&b, Vec::new()).is_empty());
}

#[test]
fn the_more_specific_rule_wins_and_the_stricter_between_equals() {
    let b = spread_board(None);
    // A board-wide 0.25 mm loses to the class's 1 mm: no finding.
    let by_scope = vec![
        skew_rule("board", NetScope::Board, 0.25),
        skew_rule("ddr", NetScope::Class("DDR".into()), 1.0),
    ];
    assert!(skew_findings(&b, by_scope).is_empty());

    // Two board-wide rules: the stricter holds.
    let equals = vec![
        skew_rule("loose", NetScope::Board, 1.0),
        skew_rule("strict", NetScope::Board, 0.3),
    ];
    let found = skew_findings(&b, equals);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].rule.as_deref(), Some("user::strict"));
    assert_eq!(found[0].required_nm, 300_000);
}

#[test]
fn a_rule_narrowed_to_a_layer_holds_no_group() {
    let b = spread_board(None);
    let on_top = vec![UserRule {
        layers: Some(1),
        ..skew_rule("top", NetScope::Board, 0.25)
    }];
    assert!(skew_findings(&b, on_top).is_empty());
}

/// #4454: the skew the tab and the answers show is the check's pick.
fn applied(b: &PcbBoard, written: Vec<UserRule>) -> Option<AppliedSkew> {
    let rules = rules_for(b, written);
    applied_skew(b, &b.options.length_groups[0], Some(&rules))
}

#[test]
fn the_applied_skew_of_a_group_with_its_own_is_the_groups() {
    let b = spread_board(Some(0.5));
    let written = vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    let skew = applied(&b, written).expect("the group sets a skew");
    assert_eq!(skew.skew_mm, 0.5);
    assert_eq!(skew.source, SkewSource::Group);
    assert_eq!(skew.source.token(), "group");
    assert_eq!(skew.source.rule_name(), None);
}

#[test]
fn the_applied_skew_of_a_rule_held_group_names_the_rule() {
    let b = spread_board(None);
    let written = vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    let skew = applied(&b, written).expect("the rule holds the group");
    assert_eq!(skew.skew_mm, 0.25);
    assert_eq!(skew.source, SkewSource::Rule("user::ddr_skew".into()));
    assert_eq!(skew.source.token(), "rule");
    assert_eq!(skew.source.rule_name(), Some("ddr_skew"));
}

#[test]
fn a_group_with_no_skew_and_no_rule_has_no_applied_skew() {
    let b = spread_board(None);
    assert_eq!(applied(&b, Vec::new()), None);
    // Without the rules (they did not compile), only the group's own.
    assert_eq!(applied_skew(&b, &b.options.length_groups[0], None), None);
    let own = spread_board(Some(0.5));
    let skew = applied_skew(&own, &own.options.length_groups[0], None);
    assert_eq!(skew.map(|s| s.source), Some(SkewSource::Group));
}

#[test]
fn a_rule_that_misses_a_member_net_gives_no_applied_skew() {
    let b = spread_board(None);
    for scope in [NetScope::Pattern("A".into()), NetScope::Net("A".into())] {
        let written = vec![skew_rule("a_only", scope.clone(), 0.25)];
        assert_eq!(applied(&b, written), None, "{scope:?}");
    }
}

#[test]
fn a_spread_on_the_rules_skew_is_no_finding() {
    let b = with_groups(10.0, 10.25, vec![group(&["A", "B"], 10.0, 1.0, None)]);
    let written = vec![skew_rule("ddr_skew", NetScope::Class("DDR".into()), 0.25)];
    assert!(skew_findings(&b, written).is_empty());
}
