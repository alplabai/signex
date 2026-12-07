//! A project ERC run as the rows, waivers and rule-set identity the
//! `signex-output` report writers take.
//!
//! The decisions are `signex_erc::report_facts`, the ones the Messages panel
//! reads; this file only lays them onto the writers' row types.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_erc::project_run::ProjectErcReport;
use signex_erc::report_facts::{self, WaiverStanding};
use signex_erc::{Severity, Violation};
use signex_output::erc_report::{ErcReportWaiver, ErcReportWaiverKind, ErcReportWaiverStatus};
use signex_output::{ErcReportRow, ErcReportRuleSet, ErcReportSeverity};
use signex_types::project::ProjectData;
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

/// The unwaived findings of `report` as report rows, sheets in path order.
pub(crate) fn rows(
    report: &ProjectErcReport,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    project_dir: &Path,
) -> Vec<ErcReportRow> {
    let mut paths: Vec<_> = report.by_path.keys().collect();
    paths.sort();
    let mut rows = Vec::new();
    for path in paths {
        let sheet_name = report_facts::sheet_label(path);
        let sheet = sheets.get(path);
        for v in &report.by_path[path] {
            rows.push(row(v, path, &sheet_name, sheet, project_dir));
        }
    }
    rows
}

fn row(
    v: &Violation,
    path: &Path,
    sheet_name: &str,
    sheet: Option<&SchematicSheet>,
    project_dir: &Path,
) -> ErcReportRow {
    ErcReportRow {
        sheet_key: sheet_path(path, project_dir),
        sheet_name: sheet_name.to_string(),
        severity: severity(v.severity),
        rule: v.display_name(),
        message: v.message.clone(),
        x: v.location.x,
        y: report_facts::shown_y(v, |y| sheet.map(|s| s.page_y(y))),
    }
}

/// The project's stored waivers, per finding then per net, with whether each
/// hid a finding in this run (the Waivers list of the ERC panel).
pub(crate) fn waivers(data: &ProjectData, report: &ProjectErcReport) -> Vec<ErcReportWaiver> {
    let Some(rules) = data.rules.as_ref() else {
        return Vec::new();
    };
    let per_finding = rules.erc_waivers.iter().map(|w| {
        let facts = report_facts::waiver_facts(w, &report.waived_findings, &report.lapsed_waivers);
        let (status, waived_count) = match facts.standing {
            WaiverStanding::Waiving(n) => (ErcReportWaiverStatus::Active, n),
            WaiverStanding::Lapsed => (ErcReportWaiverStatus::Lapsed, 0),
            WaiverStanding::Unmatched => (ErcReportWaiverStatus::Unmatched, 0),
            WaiverStanding::Incomplete => (ErcReportWaiverStatus::Incomplete, 0),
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
            severity: facts.severity.map(severity),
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

/// The rule set the run used, for the report header (#1085). A headless run
/// reads no machine preferences, so a project storing none gets the
/// built-in defaults.
pub(crate) fn rule_set(data: &ProjectData) -> ErcReportRuleSet {
    let identity =
        report_facts::rule_set_identity(data.rules.as_ref(), &HashMap::new(), &HashMap::new());
    ErcReportRuleSet {
        profile_name: identity.profile_name,
        sha256: identity.sha256,
    }
}
