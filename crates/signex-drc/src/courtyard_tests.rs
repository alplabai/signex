//! The courtyard gap is measured on the courtyard outline; the line width
//! the board draws it at is display only (maintainer decision 2026-11-24).

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::I18n;
use signex_types::pcb::{FpGraphic, PcbBoard, Point};
use signex_types::pcb_options::DrcWaiver;
use signex_types::violation::Severity;

use super::{describe_on, violations};
use crate::findings::check_report;
use crate::tests::{board, footprint};
use crate::{DrcRules, Limit, NetScope, UserRule, fingerprint, run, waiver_key};

/// The rule's minimum gap: 0.25 mm.
const LIMIT: i64 = 250_000;

/// A 2 mm square courtyard drawn at `width`, its corner at the origin.
fn courtyard(width: f64) -> FpGraphic {
    FpGraphic {
        graphic_type: "poly".into(),
        layer: "TopCourtyard".into(),
        width,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 2.0),
            Point::new(0.0, 2.0),
        ],
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// Two parts whose courtyard outlines are `gap_mm` apart, drawn at `width`.
fn two_parts(gap_mm: f64, width: f64) -> PcbBoard {
    let mut left = footprint(1, Vec::new());
    left.graphics.push(courtyard(width));
    let mut right = footprint(2, Vec::new());
    right.position = Point::new(2.0 + gap_mm, 0.0);
    right.graphics.push(courtyard(width));
    board(vec![left, right], Vec::new(), Vec::new())
}

fn rules(b: &PcbBoard) -> DrcRules {
    let gap = UserRule {
        name: "courtyard_gap".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinCourtyardGap(LIMIT)],
    };
    DrcRules::for_board(b, &[])
        .unwrap()
        .with_user_rules(b, &[], [gap])
}

/// The measured gaps of every courtyard finding on `b`.
fn gaps(b: &PcbBoard) -> Vec<i64> {
    violations(b, &rules(b))
        .iter()
        .map(|v| v.measured_nm)
        .collect()
}

#[test]
fn the_courtyard_gap_is_the_same_at_stroke_0_and_0_05() {
    let thin = gaps(&two_parts(0.2, 0.0));
    let stroked = gaps(&two_parts(0.2, 0.05));
    assert_eq!(thin, [200_000], "the outlines are 0.2 mm apart");
    assert_eq!(stroked, thin, "the stroke does not narrow the gap");
}

/// 0.27 mm passes 0.25 mm; half of a 0.05 mm stroke on each side would
/// bring it to 0.22 mm and flag it.
#[test]
fn a_stroked_courtyard_raises_no_new_gap_finding() {
    assert!(gaps(&two_parts(0.27, 0.0)).is_empty());
    assert!(gaps(&two_parts(0.27, 0.05)).is_empty());
}

/// The board's own rules, no courtyard rule among them.
fn no_rule(b: &PcbBoard) -> DrcRules {
    DrcRules::for_board(b, &[]).unwrap()
}

/// #4116: overlapping courtyards are a finding on a board with no courtyard
/// rule, naming both parts and how far they overlap.
#[test]
fn overlapping_courtyards_are_found_without_a_rule() {
    let b = two_parts(-0.5, 0.0);
    let found = violations(&b, &no_rule(&b));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, 0);
    assert_eq!(found[0].required_nm, 0);
    assert_eq!(found[0].rule, None, "no written rule set it");
    assert_eq!(
        describe_on(&b, &found[0]).as_deref(),
        Some("courtyards of U1 and U2 overlap by 0.5 mm")
    );
}

/// The same parts under a 0.25 mm rule: still one finding, the rule's.
#[test]
fn overlapping_courtyards_are_one_finding_under_a_rule() {
    let b = two_parts(-0.5, 0.0);
    let found = violations(&b, &rules(&b));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].required_nm, LIMIT);
    assert!(found[0].rule.is_some());
}

/// Courtyards that touch share no area: no finding without a rule; a rule
/// above 0 still finds the zero gap.
#[test]
fn touching_courtyards_pass_without_a_rule() {
    let b = two_parts(0.0, 0.0);
    assert!(violations(&b, &no_rule(&b)).is_empty());
    assert_eq!(gaps(&b), [0]);
}

/// Courtyards apart pass without a rule.
#[test]
fn courtyards_apart_pass_without_a_rule() {
    let b = two_parts(0.1, 0.0);
    assert!(violations(&b, &no_rule(&b)).is_empty());
}

/// Two parts turned by `rotation` degrees, the second at (`x`, `y`) mm.
fn placed_pair(x: f64, y: f64, rotation: f64) -> PcbBoard {
    let mut left = footprint(1, Vec::new());
    left.rotation = rotation;
    left.graphics.push(courtyard(0.0));
    let mut right = footprint(2, Vec::new());
    right.position = Point::new(x, y);
    right.rotation = rotation;
    right.graphics.push(courtyard(0.0));
    board(vec![left, right], Vec::new(), Vec::new())
}

/// #4116: courtyards that meet only at a corner share no area and pass
/// without a rule; a rule above 0 finds their zero gap.
#[test]
fn courtyards_meeting_at_a_corner_pass_without_a_rule() {
    let b = placed_pair(2.0, 2.0, 0.0);
    assert!(violations(&b, &no_rule(&b)).is_empty());
    assert_eq!(gaps(&b), [0]);
    let found = violations(&b, &rules(&b));
    assert_eq!(
        describe_on(&b, &found[0]).as_deref(),
        Some("courtyards of U1 and U2 touch")
    );
}

/// #4116: courtyards overlapping at a corner, by a 0.5 mm square: one
/// finding, 0.5 mm deep.
#[test]
fn courtyards_overlapping_at_a_corner_are_one_finding() {
    let b = placed_pair(1.5, 1.5, 0.0);
    let found = violations(&b, &no_rule(&b));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        describe_on(&b, &found[0]).as_deref(),
        Some("courtyards of U1 and U2 overlap by 0.5 mm")
    );
    let pair = crate::courtyard_pair(&b, &found[0]).expect("a courtyard finding");
    assert_eq!(pair.parts, ["U1", "U2"]);
    assert_eq!(pair.overlap_nm, 500_000);
}

/// #4116: two parts turned 45 degrees, 2 mm apart along x. Their 2 mm
/// squares stand on a corner, 2.83 mm across, and share a square 0.83 mm
/// across: the overlap is measured on the turned outlines.
#[test]
fn a_rotated_pair_overlaps_by_its_turned_outlines() {
    let b = placed_pair(2.0, 0.0, 45.0);
    let found = violations(&b, &no_rule(&b));
    assert_eq!(found.len(), 1, "{found:?}");
    let depth = crate::courtyard_pair(&b, &found[0])
        .expect("a courtyard finding")
        .overlap_nm;
    let expected = (2.0 * std::f64::consts::SQRT_2 - 2.0) * 1e6;
    assert!(
        (depth as f64 - expected).abs() < 1_000.0,
        "{depth} nm, about {expected} nm"
    );
    // Moved 1 mm further apart, the turned squares no longer meet.
    let apart = placed_pair(3.0, 0.0, 45.0);
    assert!(violations(&apart, &no_rule(&apart)).is_empty());
}

/// #4116: turned 45 degrees and moved (2, 2) mm, the two squares' upright
/// boxes overlap but the squares are 0.83 mm apart: no finding, and a
/// 0.25 mm rule passes them too.
#[test]
fn a_rotated_pair_whose_boxes_overlap_but_courtyards_do_not_passes() {
    let b = placed_pair(2.0, 2.0, 45.0);
    assert!(violations(&b, &no_rule(&b)).is_empty());
    assert!(gaps(&b).is_empty());
}

/// A waiver moves the no-rule finding to `waived`, as for every rule.
#[test]
fn a_waiver_suppresses_the_overlap_finding() {
    let mut b = two_parts(-0.5, 0.0);
    let rules = no_rule(&b);
    let v = violations(&b, &rules).remove(0);
    b.options.drc_waivers = vec![DrcWaiver {
        key: waiver_key(&v),
        rule: "builtin::courtyard_overlap".into(),
        note: "parts stacked on purpose".into(),
        fingerprint: fingerprint(&v, &b),
        author: String::new(),
    }];
    let report = run(&b, &rules);
    let check = check_report(
        &report,
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    let open = (check.findings.iter())
        .filter(|f| f.rule == "builtin::courtyard_overlap")
        .count();
    assert_eq!(open, 0, "{check:?}");
    assert_eq!(check.waived.len(), 1, "{check:?}");
    assert_eq!(check.waived[0].finding.rule, "builtin::courtyard_overlap");
    assert_eq!(
        check.waived[0].finding.message,
        "courtyards of U1 and U2 overlap by 0.5 mm"
    );
}
