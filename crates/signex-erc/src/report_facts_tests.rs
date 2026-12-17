use super::*;
use crate::RuleId;
use crate::project_run::WaivedFinding;
use signex_types::schematic::Point;
use std::path::PathBuf;

fn finding(space: LocationSpace) -> Violation {
    let mut v = Violation::new(
        RuleId::builtin(RuleKind::UnusedPin),
        RuleKind::UnusedPin,
        Severity::Warning,
        "Pin is not connected",
        Point::new(1.0, 10.0),
    );
    v.location_space = space;
    v
}

fn complete_waiver() -> ErcWaiver {
    ErcWaiver {
        rule_id: RuleId::builtin(RuleKind::UnusedPin).to_string(),
        objects: vec!["a".into()],
        fingerprint: "f".into(),
        reason: "test point".into(),
        ..ErcWaiver::default()
    }
}

fn hiding(waiver: &ErcWaiver) -> WaivedFinding {
    WaivedFinding {
        path: PathBuf::from("a.snxsch"),
        violation: finding(LocationSpace::ThisSheet),
        waiver: waiver.clone(),
    }
}

#[test]
fn the_page_origin_applies_only_to_a_point_in_its_own_sheet() {
    let page = |y: f64| Some(y + 100.0);
    assert_eq!(shown_y(&finding(LocationSpace::ThisSheet), page), 110.0);
    assert_eq!(shown_y(&finding(LocationSpace::Net), page), 110.0);
    let elsewhere = finding(LocationSpace::ChildSheet);
    assert_eq!(shown_y(&elsewhere, page), 10.0);
    assert_eq!(shown_y(&finding(LocationSpace::ThisSheet), |_| None), 10.0);
}

#[test]
fn a_sheet_is_labelled_by_its_file_name() {
    assert_eq!(sheet_label(Path::new("/p/sub/top.snxsch")), "top.snxsch");
}

#[test]
fn a_waiver_without_a_reason_is_incomplete_even_when_it_matches() {
    let mut w = complete_waiver();
    w.reason.clear();
    let facts = waiver_facts(&w, &[hiding(&w)], &BTreeSet::new());
    assert_eq!(facts.standing, WaiverStanding::Incomplete);
    assert_eq!(facts.severity, Some(Severity::Warning));
}

#[test]
fn a_waiver_counts_the_findings_it_hides() {
    let w = complete_waiver();
    let facts = waiver_facts(&w, &[hiding(&w), hiding(&w)], &BTreeSet::new());
    assert_eq!(facts.standing, WaiverStanding::Waiving(2));
}

#[test]
fn a_lapsed_waiver_is_told_from_an_unmatched_one() {
    let w = complete_waiver();
    let lapsed = BTreeSet::from([(w.rule_id.clone(), w.objects.clone())]);
    let facts = waiver_facts(&w, &[], &lapsed);
    assert_eq!(facts.standing, WaiverStanding::Lapsed);
    assert_eq!(facts.severity, None);
    assert_eq!(
        waiver_facts(&w, &[], &BTreeSet::new()).standing,
        WaiverStanding::Unmatched
    );
}

#[test]
fn a_project_storing_no_rules_takes_the_machine_seed() {
    let none = RuleSetIdentity {
        profile_name: None,
        sha256: crate::project_rules::seed_from_overrides(&HashMap::new(), &HashMap::new())
            .sha256_hex(),
    };
    assert_eq!(
        rule_set_identity(None, &HashMap::new(), &HashMap::new()),
        none
    );
    let severity = HashMap::from([(RuleKind::UnusedPin, Severity::Error)]);
    assert_ne!(rule_set_identity(None, &severity, &HashMap::new()), none);
}

#[test]
fn a_profile_label_says_modified_once_the_hash_moved() {
    let profile = RuleProfileRef {
        name: "Strict".into(),
        sha256: "aa".into(),
        ..RuleProfileRef::default()
    };
    assert_eq!(profile_label(&profile, "aa"), "Strict");
    assert_eq!(profile_label(&profile, "bb"), "Strict (modified)");
    let unhashed = RuleProfileRef {
        sha256: String::new(),
        ..profile
    };
    assert_eq!(profile_label(&unhashed, "bb"), "Strict");
}
