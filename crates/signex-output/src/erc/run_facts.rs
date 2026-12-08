//! The report's rows, waivers and rule set, built once from what an ERC run
//! decided (`signex_erc::report_facts`).
//!
//! The Tools > Reports > ERC Report export and `signex-batch erc` both call
//! these, each feeding its own state, so a waiver's status, a net waiver's
//! subject, a severity and a sheet path are mapped in one place.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use signex_erc::Severity;
use signex_erc::project_run::WaivedFinding;
use signex_erc::report_facts::{self, WaiverStanding};
use signex_types::project::ProjectRules;

use super::report::{ErcReportWaiver, ErcReportWaiverKind, ErcReportWaiverStatus};
use super::{ErcReportRow, ErcReportRuleSet, ErcReportSeverity};

/// A finding's severity as the report names it; anything below a warning is
/// info.
pub fn severity(severity: Severity) -> ErcReportSeverity {
    match severity {
        Severity::Error => ErcReportSeverity::Error,
        Severity::Warning => ErcReportSeverity::Warning,
        _ => ErcReportSeverity::Info,
    }
}

/// `path` relative to the project folder when it lies inside it, so a report
/// does not carry the local folder layout; otherwise the path as is.
pub fn sheet_path(path: &Path, project_dir: Option<&Path>) -> String {
    project_dir
        .and_then(|dir| path.strip_prefix(dir).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

/// One finding as a report row. `at` is the finding's X and the Y it shows
/// (`report_facts::shown_y`).
pub fn row(
    sheet: &Path,
    project_dir: Option<&Path>,
    sheet_name: &str,
    finding_severity: Severity,
    rule: &str,
    message: &str,
    at: (f64, f64),
) -> ErcReportRow {
    ErcReportRow {
        sheet_key: sheet_path(sheet, project_dir),
        sheet_name: sheet_name.to_string(),
        severity: severity(finding_severity),
        rule: rule.to_string(),
        message: message.to_string(),
        x: at.0,
        y: at.1,
    }
}

/// The project's stored waivers, per finding then per net, with whether each
/// hid a finding in the run (the Waivers list of the ERC panel). Empty when
/// the project stores no rules.
pub fn waivers(
    rules: Option<&ProjectRules>,
    waived_findings: &[WaivedFinding],
    lapsed: &BTreeSet<(String, Vec<String>)>,
    waived_hidden: &BTreeMap<(String, String), usize>,
) -> Vec<ErcReportWaiver> {
    let Some(rules) = rules else {
        return Vec::new();
    };
    let per_finding = rules.erc_waivers.iter().map(|w| {
        let facts = report_facts::waiver_facts(w, waived_findings, lapsed);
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
            let hidden = waived_hidden
                .get(&(rule_id.clone(), net.clone()))
                .copied()
                .unwrap_or(0);
            net_waiver(rule_id, net, hidden)
        })
    });
    per_finding.chain(per_net).collect()
}

/// A per-net waiver (#1581), which records no reason or author: active when
/// it hid a finding in the run.
pub fn net_waiver(rule_id: &str, net: &str, hidden: usize) -> ErcReportWaiver {
    ErcReportWaiver {
        kind: ErcReportWaiverKind::PerNet,
        rule_id: rule_id.to_string(),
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
}

/// The rule set a run used, for the report header (#1085): the project's
/// stored rules, or the machine's overrides when it stores none.
pub fn rule_set(
    stored: Option<&ProjectRules>,
    machine_severity: &HashMap<signex_erc::RuleKind, Severity>,
    machine_pin_matrix: &HashMap<(u8, u8), Severity>,
) -> ErcReportRuleSet {
    let identity = report_facts::rule_set_identity(stored, machine_severity, machine_pin_matrix);
    ErcReportRuleSet {
        profile_name: identity.profile_name,
        sha256: identity.sha256,
        rule_source: None,
        rule_source_note: None,
    }
}

#[cfg(test)]
#[path = "run_facts_tests.rs"]
mod tests;
