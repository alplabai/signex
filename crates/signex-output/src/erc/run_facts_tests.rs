use super::*;
use signex_erc::{RuleId, RuleKind, Violation};
use signex_types::project::ErcWaiver;
use signex_types::schematic::Point;
use std::path::PathBuf;

fn waiver() -> ErcWaiver {
    ErcWaiver {
        rule_id: "builtin::unused_pin".into(),
        objects: vec!["u".into()],
        fingerprint: "f".into(),
        message: "Pin on TP1 is not connected".into(),
        reason: "test point".into(),
        author: "A. Designer".into(),
        date: "2026-10-29".into(),
        ..ErcWaiver::default()
    }
}

fn rules_with(w: ErcWaiver) -> ProjectRules {
    let mut rules = ProjectRules::default();
    rules.erc_waivers.push(w);
    rules
}

#[test]
fn waivers_map_into_the_report_with_their_status() {
    let w = waiver();
    let rules = rules_with(w.clone());
    let lapsed = BTreeSet::from([(w.rule_id.clone(), w.objects.clone())]);
    let listed = waivers(Some(&rules), &[], &lapsed, &BTreeMap::new());
    assert_eq!(listed[0].status, ErcReportWaiverStatus::Lapsed);
    assert_eq!(
        (listed[0].reason.as_str(), listed[0].waived_count),
        ("test point", 0)
    );

    let hiding = WaivedFinding {
        path: PathBuf::from("a.snxsch"),
        violation: Violation::new(
            RuleId::builtin(RuleKind::UnusedPin),
            RuleKind::UnusedPin,
            Severity::Warning,
            "Pin is not connected",
            Point::new(1.0, 2.0),
        ),
        waiver: w,
    };
    let listed = waivers(Some(&rules), &[hiding], &BTreeSet::new(), &BTreeMap::new());
    assert_eq!(listed[0].status, ErcReportWaiverStatus::Active);
    assert_eq!(listed[0].waived_count, 1);
    assert_eq!(listed[0].severity, Some(ErcReportSeverity::Warning));
}

#[test]
fn a_net_waiver_is_active_only_when_it_hid_a_finding() {
    let net = net_waiver("user::r", "VBUS", 2);
    assert_eq!(net.kind, ErcReportWaiverKind::PerNet);
    assert_eq!(net.subject, "net VBUS");
    assert_eq!(net.status, ErcReportWaiverStatus::Active);
    assert_eq!(net.waived_count, 2);
    assert_eq!(
        net_waiver("user::r", "VBUS", 0).status,
        ErcReportWaiverStatus::Unmatched
    );
}

#[test]
fn report_sheet_paths_are_relative_to_the_project_folder() {
    let dir = std::path::Path::new("/home/me/proj");
    assert_eq!(
        sheet_path(&dir.join("sheets").join("power.snxsch"), Some(dir)),
        std::path::Path::new("sheets")
            .join("power.snxsch")
            .display()
            .to_string()
    );
    let outside = std::path::Path::new("/elsewhere/x.snxsch");
    assert_eq!(
        sheet_path(outside, Some(dir)),
        outside.display().to_string()
    );
    assert_eq!(sheet_path(outside, None), outside.display().to_string());
}

#[test]
fn a_severity_below_a_warning_is_info() {
    assert_eq!(severity(Severity::Error), ErcReportSeverity::Error);
    assert_eq!(severity(Severity::Warning), ErcReportSeverity::Warning);
    assert_eq!(severity(Severity::Info), ErcReportSeverity::Info);
    assert_eq!(severity(Severity::Off), ErcReportSeverity::Info);
}
