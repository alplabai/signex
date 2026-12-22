//! #4095: a board with no outline. The missing-outline finding and the gap
//! of the edge rules it left unchecked are kept apart: the finding can be
//! waived, the gap stays until a run on a board with an outline. The other
//! checks run and report as before.

use std::collections::BTreeMap;

use serde_json::Map;
use signex_i18n::I18n;
use signex_types::check::CheckReport;
use signex_types::pcb::{PadType, PcbBoard, Point};
use signex_types::pcb_layout_plan::{LayoutPlan, LayoutStage};
use signex_types::pcb_options::DrcWaiver;
use signex_types::violation::Severity;

use crate::findings::check_report;
use crate::layout_plan::{PlanInput, StageState, plan_status};
use crate::tests::{board, footprint, pad, track};
use crate::{
    DrcReport, DrcRules, Limit, NetScope, UserRule, ViolationKind, fingerprint, run, waiver_key,
};

use super::note_missing_outline;

const PART_RULE: &str = "builtin::part_outside_board";
const FINDING_RULE: &str = "builtin::missing_board_outline";

/// A written rule keeping copper 0.3 mm from the board edge.
fn edge_rule() -> UserRule {
    UserRule {
        name: "edge".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinEdgeClearance(300_000)],
    }
}

/// One part (one pad of no net) and two tracks of nets 1 and 2 crossing
/// each other: a real short. No outline.
fn crowded() -> PcbBoard {
    let part = footprint(1, vec![pad(11, (0.0, 0.0), 0, PadType::Smd, "TopCopper")]);
    let tracks = vec![
        track(1, (0.0, 5.0), (10.0, 5.0), 1, "TopCopper"),
        track(2, (5.0, 0.0), (5.0, 10.0), 2, "TopCopper"),
    ];
    board(vec![part], tracks, Vec::new())
}

fn square_outline() -> Vec<Point> {
    [(-20.0, -20.0), (40.0, -20.0), (40.0, 40.0), (-20.0, 40.0)]
        .iter()
        .map(|&(x, y)| Point::new(x, y))
        .collect()
}

/// The whole-board run Run DRC and `check_drc` make: the plain run, then
/// the missing outline noted.
fn full_run(b: &PcbBoard, rules: &DrcRules) -> DrcReport {
    let mut report = run(b, rules);
    note_missing_outline(&mut report, b);
    report
}

fn with_edge_rule(b: &PcbBoard) -> DrcRules {
    DrcRules::new(200_000).with_user_rules(b, &[], vec![edge_rule()])
}

fn checked(report: &DrcReport, b: &PcbBoard) -> CheckReport {
    check_report(
        report,
        b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    )
}

/// The gap a check report names for the missing outline, its text without
/// the bidi isolation marks.
fn outline_gap(check: &CheckReport) -> Option<String> {
    (check.gaps.iter())
        .find(|gap| gap.code == "drc-note-no-outline")
        .map(|gap| gap.message.replace(['\u{2068}', '\u{2069}'], ""))
}

/// Acceptance 1 and the comment's case: parts and a real short, no
/// outline. The short is kept, one missing-outline finding is added and the
/// gap names the edge rules left unchecked; with an outline both go.
#[test]
fn no_outline_keeps_the_copper_finding_and_names_the_unchecked_edge_rules() {
    let mut b = crowded();
    let rules = with_edge_rule(&b);
    let report = full_run(&b, &rules);
    assert_eq!(report.count(ViolationKind::Short), 1, "{report:?}");
    assert_eq!(report.count(ViolationKind::MissingBoardOutline), 1);
    assert_eq!(report.edge_rules_unchecked, [PART_RULE, "user::edge"]);
    assert!(!report.is_clean());
    let finding = (report.violations.iter())
        .find(|v| v.kind == ViolationKind::MissingBoardOutline)
        .expect("the finding");
    assert!(finding.items.is_empty(), "{finding:?}");

    let check = checked(&report, &b);
    let rules_found: Vec<&str> = check.findings.iter().map(|f| f.rule.as_str()).collect();
    assert!(rules_found.contains(&"builtin::short"), "{rules_found:?}");
    assert!(rules_found.contains(&FINDING_RULE), "{rules_found:?}");
    let said = (check.findings.iter())
        .find(|f| f.rule == FINDING_RULE)
        .map(|f| f.message.clone());
    assert_eq!(said.as_deref(), Some("the board has no outline"));
    let gap = outline_gap(&check).expect("the gap");
    assert!(
        gap.contains(PART_RULE) && gap.contains("user::edge"),
        "{gap}"
    );

    b.outline = square_outline();
    let report = full_run(&b, &with_edge_rule(&b));
    assert_eq!(report.count(ViolationKind::MissingBoardOutline), 0);
    assert!(report.edge_rules_unchecked.is_empty(), "{report:?}");
    assert_eq!(report.count(ViolationKind::Short), 1);
    assert_eq!(outline_gap(&checked(&report, &b)), None);
}

/// Waiving the finding moves it to `waived`; the gap stays in the report,
/// in its typed gaps and in the layout plan's Checks stage.
#[test]
fn a_waived_missing_outline_finding_leaves_the_gap() {
    let mut b = crowded();
    b.segments.clear();
    let rules = DrcRules::new(200_000);
    let report = full_run(&b, &rules);
    let v = (report.violations.iter())
        .find(|v| v.kind == ViolationKind::MissingBoardOutline)
        .cloned()
        .expect("the finding");
    b.options.drc_waivers = vec![DrcWaiver {
        key: waiver_key(&v),
        rule: FINDING_RULE.into(),
        note: "the outline comes from the enclosure later".into(),
        fingerprint: fingerprint(&v, &b),
        author: String::new(),
    }];
    let report = full_run(&b, &rules);
    let check = checked(&report, &b);
    assert!(
        check.findings.iter().all(|f| f.rule != FINDING_RULE),
        "{check:?}"
    );
    assert_eq!(check.waived.len(), 1, "{check:?}");
    assert_eq!(check.waived[0].finding.rule, FINDING_RULE);
    let gap = outline_gap(&check).expect("a waiver does not clear the gap");
    assert!(gap.contains(PART_RULE), "{gap}");
    assert!(check.incomplete, "{check:?}");

    let requirements: Vec<String> = Vec::new();
    let input = PlanInput {
        board: &b,
        net_classes: &[],
        requirements: &requirements,
        drc: Some(&report),
    };
    let all = plan_status(&LayoutPlan::default(), &input);
    let stage = (all.iter())
        .find(|s| s.stage == LayoutStage::Checks)
        .expect("the checks stage");
    assert_eq!(stage.state, StageState::Failing, "{stage:?}");
    assert_eq!(stage.counts["waived"], 1);
    assert!(
        stage.reasons.iter().any(|r| r.contains(PART_RULE)),
        "{stage:?}"
    );
}

/// The issue's "copper or parts": copper with no edge rule in force gets the finding, as
/// any copper or part does, but no gap, since no edge rule had anything to
/// check; the plain run's findings stay. A board with nothing on it gets
/// neither, edge rule or not.
#[test]
fn copper_alone_gets_the_finding_but_no_gap_and_an_empty_board_neither() {
    let mut copper_only = crowded();
    copper_only.footprints.clear();
    let rules = DrcRules::new(200_000);
    let plain = run(&copper_only, &rules);
    let report = full_run(&copper_only, &rules);
    assert_eq!(report.count(ViolationKind::MissingBoardOutline), 1);
    assert!(report.edge_rules_unchecked.is_empty(), "{report:?}");
    assert_eq!(report.violations.len(), plain.violations.len() + 1);
    assert_eq!(outline_gap(&checked(&report, &copper_only)), None);
    let empty = board(Vec::new(), Vec::new(), Vec::new());
    let report = full_run(&empty, &with_edge_rule(&empty));
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(full_run(&empty, &rules), run(&empty, &rules));
}

/// An edge rule switched off is not in force: the gap does not name it.
/// The board still has a part and no outline, so it gets the finding
/// (#4095, copper or parts).
#[test]
fn an_edge_rule_switched_off_is_not_named() {
    let mut b = crowded();
    b.segments.clear();
    let mut off = signex_types::project::DrcRuleSet::default();
    off.severity.insert(PART_RULE.into(), "off".into());
    let mut rules = DrcRules::new(200_000);
    rules.severities = crate::resolve_severities(Some(&off), None);
    let report = full_run(&b, &rules);
    assert!(report.edge_rules_unchecked.is_empty(), "{report:?}");
    assert_eq!(report.count(ViolationKind::MissingBoardOutline), 1);
}

/// #4095 review: the finding names no item, so its Messages line names no
/// place (it once read "at (0, 0) mm", the board's zero); a finding that
/// names items keeps its place.
#[test]
fn the_messages_line_of_a_finding_with_no_item_names_no_place() {
    let b = crowded();
    let report = full_run(&b, &DrcRules::new(200_000));
    let line = |kind: ViolationKind| {
        let v = (report.violations.iter())
            .find(|v| v.kind == kind)
            .expect("the finding");
        crate::findings::messages_line(v, Some(&b), &BTreeMap::new())
    };
    assert_eq!(
        line(ViolationKind::MissingBoardOutline),
        "DRC: the board has no outline"
    );
    let short = line(ViolationKind::Short);
    assert!(short.contains(" at (") && short.ends_with(" mm"), "{short}");
}

/// #4095 review: the rules a run could not check are named, so the Rules tab
/// and `rules_get` never read an edge rule with no finding as a pass: the
/// edge rules of a board with no outline, and every written edge rule when
/// the edge check was skipped for an outline point (#3764). A board whose
/// edge was checked leaves none.
#[test]
fn the_edge_rules_a_run_could_not_check_are_named() {
    let b = crowded();
    let report = full_run(&b, &with_edge_rule(&b));
    assert!(!report.rule_results().contains_key("user::edge"));
    let named = report.rules_not_checked();
    assert!(named.contains("user::edge"), "{named:?}");

    let mut outlined = crowded();
    outlined.outline = square_outline();
    let mut report = full_run(&outlined, &with_edge_rule(&outlined));
    assert!(report.rules_not_checked().is_empty(), "{report:?}");
    report.edge_unchecked = Some(pcb_geom::GeomError::Unrepresentable("board outline"));
    assert_eq!(
        report.rules_not_checked(),
        std::collections::BTreeSet::from(["user::edge".to_string()])
    );
}
