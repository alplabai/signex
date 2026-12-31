//! #4365: the design rule check reports length-matching groups as the
//! Length Matching tab measures them: one finding per member over, short,
//! unrouted or missing, and one per group whose spread is over its skew,
//! the skew compared in whole nm.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::I18n;
use signex_types::pcb::{NetDef, PcbBoard, Segment};
use signex_types::pcb_length::{LengthGroup, LengthTopology};
use signex_types::pcb_options::DrcWaiver;

use super::*;
use crate::findings::check_report;
use crate::tests::{board, id, track};
use crate::{DrcRules, fingerprint, run, waiver_key};

/// Net `n` named `name`, routed as one straight top track `length` mm long
/// on row `n` (2 mm apart, far from each other's clearance).
fn net(n: u32, length: f64) -> Segment {
    let y = f64::from(n) * 2.0;
    track(u128::from(n), (0.0, y), (length, y), n, "TopCopper")
}

/// A board with nets A (1), B (2) and C (3), A and B routed `a` and `b`
/// mm long, C not routed, and `groups`.
pub(super) fn with_groups(a: f64, b: f64, groups: Vec<LengthGroup>) -> PcbBoard {
    let mut board = board(Vec::new(), vec![net(1, a), net(2, b)], Vec::new());
    board.nets = [(1, "A"), (2, "B"), (3, "C")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    board.options.length_groups = groups;
    board
}

pub(super) fn group(
    members: &[&str],
    target_mm: f64,
    tolerance_mm: f64,
    skew_mm: Option<f64>,
) -> LengthGroup {
    LengthGroup {
        uuid: id(0x4365),
        name: "DDR".into(),
        target_mm,
        tolerance_mm,
        topology: LengthTopology::Chain,
        members: members.iter().map(|m| (*m).to_string()).collect(),
        skew_mm,
    }
}

/// The length findings of a full run of `board`.
fn length_findings(board: &PcbBoard) -> Vec<Violation> {
    (run(board, &DrcRules::new(200_000)).violations.into_iter())
        .filter(|v| v.length_group.is_some())
        .collect()
}

fn messages(board: &PcbBoard) -> Vec<String> {
    let report = run(board, &DrcRules::new(200_000));
    let check = check_report(
        &report,
        board,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    (check.findings.into_iter())
        .filter(|f| f.rule.starts_with("builtin::matched_length"))
        .map(|f| f.message)
        .collect()
}

#[test]
fn rev4381_a_group_measured_through_an_unusable_stack_is_not_a_clean_complete_run() {
    use signex_types::pcb_stack::{LayerStack, StackLayerKind};

    // B: 5 mm on top, a through via, 4.9 mm on the bottom = 9.9 mm of track.
    let mut b = with_groups(10.0, 5.0, vec![group(&["A", "B"], 10.0, 0.25, Some(0.25))]);
    b.vias.push(crate::tests::via(1, (5.0, 4.0), 2));
    b.segments
        .push(track(9, (5.0, 4.0), (9.9, 4.0), 2, "BottomCopper"));
    let healthy = LayerStack::derived(&b.layers, b.thickness);
    let mut unusable = healthy.clone();
    for row in &mut unusable.layers {
        if row.kind == StackLayerKind::Dielectric {
            row.thickness_mm = 0.0;
        }
    }
    let outcome = |b: &PcbBoard| {
        let report = run(b, &DrcRules::new(200_000));
        (
            length_findings(b),
            crate::findings::run_is_complete(&report),
        )
    };

    b.stackup = Some(healthy);
    let (found, complete) = outcome(&b);
    assert!(
        (found.iter()).any(|v| v.kind == ViolationKind::MatchedLengthSkew),
        "control: the barrel counts: {found:?}"
    );
    assert!(complete, "control: the healthy run is complete");

    b.stackup = Some(unusable);
    let (found, complete) = outcome(&b);
    assert!(
        !found.is_empty() || !complete,
        "no length finding, and the run says it is complete"
    );
}

/// Two members 0.343 mm apart against a 0.25 mm skew give one finding
/// naming the longest and shortest, the spread and the skew; both members
/// are in the band, so no member finding.
#[test]
fn a_spread_over_the_skew_is_one_finding() {
    let b = with_groups(
        10.0,
        10.343,
        vec![group(&["A", "B"], 10.0, 1.0, Some(0.25))],
    );
    let found = length_findings(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    let v = &found[0];
    assert_eq!(v.kind, ViolationKind::MatchedLengthSkew);
    assert_eq!(v.nets, (2, 1), "longest, then shortest");
    assert_eq!(v.measured_nm, 343_000);
    assert_eq!(v.required_nm, 250_000);
    assert_eq!(
        messages(&b),
        [
            "length group DDR spreads 0.343 mm from B (10.343 mm) to A (10 mm), needs at most 0.25 mm (group skew)"
        ]
    );
}

/// With both a target and a skew set, both are checked: B over its band
/// and the pair over the skew give one finding of each rule.
#[test]
fn a_group_with_a_target_and_a_skew_checks_both() {
    let b = with_groups(
        10.0,
        10.343,
        vec![group(&["A", "B"], 10.0, 0.25, Some(0.25))],
    );
    let found = length_findings(&b);
    let kinds: Vec<_> = found.iter().map(|v| v.kind).collect();
    assert_eq!(
        kinds,
        [
            ViolationKind::MatchedLength,
            ViolationKind::MatchedLengthSkew
        ],
        "{found:?}"
    );
    assert_eq!(found[0].nets, (2, 2), "B is the member over");
    assert_eq!(
        messages(&b),
        [
            "B in length group DDR is over: 10.343 mm, +0.343 mm from its target 10 ± 0.25 mm",
            "length group DDR spreads 0.343 mm from B (10.343 mm) to A (10 mm), needs at most 0.25 mm (group skew)",
        ]
    );
}

/// A spread equal to the skew passes: compared in whole nm.
#[test]
fn a_spread_on_the_skew_is_no_finding() {
    let b = with_groups(10.0, 10.25, vec![group(&["A", "B"], 10.0, 1.0, Some(0.25))]);
    assert!(length_findings(&b).is_empty());
    let skew = report(&b)[0].skew().expect("two measured members");
    assert!(!skew.is_over, "{skew:?}");
    assert_eq!((skew.longest.as_str(), skew.shortest.as_str()), ("B", "A"));
}

/// A group without a skew checks none, however far apart its members are.
#[test]
fn a_group_without_a_skew_checks_no_spread() {
    let b = with_groups(10.0, 10.9, vec![group(&["A", "B"], 10.5, 1.0, None)]);
    assert!(length_findings(&b).is_empty());
    assert_eq!(report(&b)[0].skew(), None);
}

/// One member over its group's band is one finding, with the numbers the
/// tab shows: its length, its Δ from the target and the band.
#[test]
fn a_member_over_the_band_is_one_finding() {
    let b = with_groups(28.4, 28.91, vec![group(&["A", "B"], 28.5, 0.25, None)]);
    let found = length_findings(&b);
    assert_eq!(found.len(), 1, "{found:?}");
    let v = &found[0];
    assert_eq!(v.kind, ViolationKind::MatchedLength);
    assert_eq!(v.nets, (2, 2));
    assert_eq!(v.measured_nm, 28_910_000);
    assert_eq!(v.required_nm, 28_500_000);
    assert_eq!(
        messages(&b),
        ["B in length group DDR is over: 28.91 mm, +0.41 mm from its target 28.5 ± 0.25 mm"]
    );
}

/// A short member says so, with a negative Δ.
#[test]
fn a_member_short_of_the_band_says_short() {
    let b = with_groups(28.0, 28.5, vec![group(&["A", "B"], 28.5, 0.25, None)]);
    assert_eq!(
        messages(&b),
        ["A in length group DDR is short: 28 mm, -0.5 mm from its target 28.5 ± 0.25 mm"]
    );
}

/// An unrouted member and a name the board does not have are reported as
/// the tab reports them, under their own warning rule; they take no part
/// in the spread.
#[test]
fn unrouted_and_missing_members_are_reported_and_left_out_of_the_spread() {
    let b = with_groups(
        10.0,
        10.1,
        vec![group(&["A", "B", "C", "GONE"], 10.0, 1.0, Some(0.25))],
    );
    let found = length_findings(&b);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        (found.iter()).all(|v| v.kind == ViolationKind::MatchedLengthUnrouted),
        "{found:?}"
    );
    // The check report's order: one rule, so by message.
    assert_eq!(
        messages(&b),
        [
            "C in length group DDR is unrouted",
            "length group DDR names GONE, which the board does not have",
        ]
    );
    let statuses: Vec<_> = report(&b)[0].members.iter().map(|m| m.status).collect();
    assert_eq!(
        statuses,
        [
            MemberStatus::InBand,
            MemberStatus::InBand,
            MemberStatus::Unrouted,
            MemberStatus::Missing
        ]
    );
}

/// Each member's finding has a key of its own, which a reroute keeps; a
/// waiver lapses when the length changes.
#[test]
fn a_length_finding_is_keyed_by_group_and_member_and_waivable() {
    let mut b = with_groups(
        10.0,
        10.0,
        vec![group(&["A", "B", "C", "GONE"], 20.0, 1.0, None)],
    );
    let found = length_findings(&b);
    assert_eq!(found.len(), 4, "{found:?}");
    let keys: std::collections::BTreeSet<_> = found.iter().map(waiver_key).collect();
    assert_eq!(keys.len(), 4, "one key per member");

    let a = (found.iter())
        .find(|v| v.length_group.as_ref().and_then(|s| s.member.as_deref()) == Some("A"))
        .cloned()
        .expect("A is short");
    b.options.drc_waivers = vec![DrcWaiver {
        key: waiver_key(&a),
        rule: "builtin::matched_length".into(),
        note: "tuned later".into(),
        fingerprint: fingerprint(&a, &b),
        author: String::new(),
    }];
    assert_eq!(messages(&b).len(), 3, "A is waived");

    b.segments[0].end.x = 11.0;
    let moved = (length_findings(&b).into_iter())
        .find(|v| v.length_group.as_ref().and_then(|s| s.member.as_deref()) == Some("A"))
        .expect("A is still short");
    assert_eq!(waiver_key(&moved), waiver_key(&a), "the key stays");
    assert_ne!(fingerprint(&moved, &b), fingerprint(&a, &b));
    assert_eq!(messages(&b).len(), 4, "the waiver lapsed");
}

/// The rules are built in: over, short and over-skew are errors; unrouted
/// and missing are warnings, like an unconnected link.
#[test]
fn the_length_rules_are_built_in_errors_and_unrouted_is_a_warning() {
    use signex_types::violation::Severity;
    let builtin = crate::DrcSeverities::builtin();
    for kind in [
        ViolationKind::MatchedLength,
        ViolationKind::MatchedLengthSkew,
    ] {
        assert_eq!(builtin.of(kind), Some(Severity::Error), "{kind:?}");
    }
    assert_eq!(
        builtin.of(ViolationKind::MatchedLengthUnrouted),
        Some(Severity::Warning)
    );
    assert_eq!(
        ViolationKind::MatchedLengthSkew.rule_id(),
        "builtin::matched_length_skew"
    );
    assert_eq!(
        ViolationKind::MatchedLengthUnrouted.rule_id(),
        "builtin::matched_length_unrouted"
    );
}
