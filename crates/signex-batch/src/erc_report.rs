//! A project ERC run as the rows, waivers and rule-set identity the
//! `signex-output` report writers take.
//!
//! The row model is the Messages panel's (`build_erc_diagnostic_entries`):
//! sheets in path order, findings in report order, the rule's display name,
//! and Y counted from the sheet's page origin.

use std::collections::HashMap;
use std::path::Path;

use signex_erc::project_run::ProjectErcReport;
use signex_erc::{LocationSpace, Severity, Violation};
use signex_output::erc_report::{ErcReportWaiver, ErcReportWaiverKind, ErcReportWaiverStatus};
use signex_output::{ErcReportRow, ErcReportRuleSet, ErcReportSeverity};
use signex_types::project::{ProjectData, RuleProfileRef, rule_set_sha256};
use signex_types::schematic::SchematicSheet;

fn severity(severity: Severity) -> ErcReportSeverity {
    match severity {
        Severity::Error => ErcReportSeverity::Error,
        Severity::Warning => ErcReportSeverity::Warning,
        _ => ErcReportSeverity::Info,
    }
}

/// `path` relative to the project folder when it lies inside it, so a report
/// does not carry the local folder layout.
fn sheet_path(path: &Path, project_dir: &Path) -> String {
    path.strip_prefix(project_dir)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// The Y a finding's location shows: from the page origin of the sheet it is
/// in, when the point is that sheet's own (#2034).
fn shown_y(v: &Violation, sheet: Option<&SchematicSheet>) -> f64 {
    let own = matches!(
        v.location_space,
        LocationSpace::ThisSheet | LocationSpace::Net
    );
    match sheet {
        Some(sheet) if own => sheet.page_y(v.location.y),
        _ => v.location.y,
    }
}

/// The unwaived findings of `report` as report rows, sheets in path order.
pub(crate) fn rows(
    report: &ProjectErcReport,
    sheets: &HashMap<std::path::PathBuf, SchematicSheet>,
    project_dir: &Path,
) -> Vec<ErcReportRow> {
    let mut paths: Vec<_> = report.by_path.keys().collect();
    paths.sort();
    let mut rows = Vec::new();
    for path in paths {
        let sheet_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        for v in &report.by_path[path] {
            rows.push(ErcReportRow {
                sheet_key: sheet_path(path, project_dir),
                sheet_name: sheet_name.clone(),
                severity: severity(v.severity),
                rule: v.display_name(),
                message: v.message.clone(),
                x: v.location.x,
                y: shown_y(v, sheets.get(path)),
            });
        }
    }
    rows
}

/// The project's stored waivers, per finding then per net, with whether each
/// hid a finding in this run (the Waivers list of the ERC panel).
pub(crate) fn waivers(data: &ProjectData, report: &ProjectErcReport) -> Vec<ErcReportWaiver> {
    let Some(rules) = data.rules.as_ref() else {
        return Vec::new();
    };
    let per_finding = rules.erc_waivers.iter().map(|w| {
        let hidden: Vec<&Violation> = (report.waived_findings.iter())
            .filter(|f| f.waiver.same_identity(&w.rule_id, &w.objects))
            .map(|f| &f.violation)
            .collect();
        let identity = (w.rule_id.clone(), w.objects.clone());
        let (status, waived_count) = if !w.is_complete() {
            (ErcReportWaiverStatus::Incomplete, 0)
        } else if !hidden.is_empty() {
            (ErcReportWaiverStatus::Active, hidden.len())
        } else if report.lapsed_waivers.contains(&identity) {
            (ErcReportWaiverStatus::Lapsed, 0)
        } else {
            (ErcReportWaiverStatus::Unmatched, 0)
        };
        ErcReportWaiver {
            kind: ErcReportWaiverKind::PerFinding,
            rule_id: w.rule_id.clone(),
            subject: w.message.clone(),
            reason: w.reason.clone(),
            author: w.author.clone(),
            date: w.date.clone(),
            status,
            waived_count,
            severity: hidden.first().map(|v| severity(v.severity)),
        }
    });
    let per_net = rules.erc_net_waivers.iter().flat_map(|(rule_id, nets)| {
        nets.iter().map(move |net| {
            let hidden = (report.waived_hidden)
                .get(&(rule_id.clone(), net.clone()))
                .copied()
                .unwrap_or(0);
            ErcReportWaiver {
                kind: ErcReportWaiverKind::PerNet,
                rule_id: rule_id.clone(),
                subject: format!("net {net}"),
                reason: String::new(),
                author: String::new(),
                date: String::new(),
                status: if hidden > 0 {
                    ErcReportWaiverStatus::Active
                } else {
                    ErcReportWaiverStatus::Unmatched
                },
                waived_count: hidden,
                severity: None,
            }
        })
    });
    per_finding.chain(per_net).collect()
}

/// The rule set the run used, for the report header (#1085): the stored
/// profile and hash, or the built-in defaults when the project stores none.
pub(crate) fn rule_set(data: &ProjectData) -> ErcReportRuleSet {
    let Some(rules) = data.rules.as_ref() else {
        return ErcReportRuleSet {
            profile_name: None,
            sha256: signex_erc::project_rules::seed_from_overrides(
                &HashMap::new(),
                &HashMap::new(),
            )
            .sha256_hex(),
        };
    };
    let rule_set = rule_set_sha256(&rules.erc, &rules.drc);
    let profile_name = (rules.profile.as_ref())
        .filter(|r| !r.name.is_empty())
        .map(|r| profile_label(r, &rule_set));
    ErcReportRuleSet {
        profile_name,
        sha256: rules.erc.sha256_hex(),
    }
}

/// The profile the project was seeded from; only a matching rule-set hash
/// says the rules still are that profile.
fn profile_label(profile: &RuleProfileRef, rule_set: &str) -> String {
    if profile.sha256.is_empty() || profile.sha256 == rule_set {
        profile.name.clone()
    } else {
        format!("{} (modified)", profile.name)
    }
}
