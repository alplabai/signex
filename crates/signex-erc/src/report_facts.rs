//! What an ERC run says about its rows, waivers and rule set, decided once.
//!
//! The Messages panel and the headless `signex-batch erc` report read these;
//! each maps the facts onto its own row type, so the decisions (which Y a
//! finding shows, what a waiver did, which rule set a run used) never differ
//! between the two.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use signex_types::project::{DrcRuleSet, ErcWaiver, ProjectRules, RuleProfileRef, rules_sha256};

use crate::project_run::WaivedFinding;
use crate::{LocationSpace, RuleKind, Severity, Violation};

/// The file name a sheet is listed under, or the whole path when it has none.
pub fn sheet_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Whether the finding's point is in its own sheet's coordinates, so a page
/// origin applies to it and a click can place the cursor there.
pub fn is_sheet_space(v: &Violation) -> bool {
    matches!(
        v.location_space,
        LocationSpace::ThisSheet | LocationSpace::Net
    )
}

/// The Y a finding's location shows: from the page origin of the sheet it is
/// in, when the point is that sheet's own (#2034). `page_y` maps a sheet Y to
/// the page, or `None` when the sheet's page is not known.
pub fn shown_y(v: &Violation, page_y: impl FnOnce(f64) -> Option<f64>) -> f64 {
    let y = v.location.y;
    if !is_sheet_space(v) {
        return y;
    }
    page_y(y).unwrap_or(y)
}

/// What the newest run made of a stored per-finding waiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaiverStanding {
    /// It hides this many findings.
    Waiving(usize),
    /// An involved object changed: the finding is back.
    Lapsed,
    /// No finding of this rule on these objects (fixed, or not run yet).
    Unmatched,
    /// No reason (hand-edited file): never honoured.
    Incomplete,
}

/// A per-finding waiver's standing, with the severity of the first finding it
/// hides in the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaiverFacts {
    pub standing: WaiverStanding,
    pub severity: Option<Severity>,
}

/// What `waived_findings` and `lapsed` say of `waiver`.
pub fn waiver_facts(
    waiver: &ErcWaiver,
    waived_findings: &[WaivedFinding],
    lapsed: &BTreeSet<(String, Vec<String>)>,
) -> WaiverFacts {
    let hidden: Vec<&Violation> = waived_findings
        .iter()
        .filter(|f| f.waiver.same_identity(&waiver.rule_id, &waiver.objects))
        .map(|f| &f.violation)
        .collect();
    let identity = (waiver.rule_id.clone(), waiver.objects.clone());
    let standing = if !waiver.is_complete() {
        WaiverStanding::Incomplete
    } else if !hidden.is_empty() {
        WaiverStanding::Waiving(hidden.len())
    } else if lapsed.contains(&identity) {
        WaiverStanding::Lapsed
    } else {
        WaiverStanding::Unmatched
    };
    WaiverFacts {
        standing,
        severity: hidden.first().map(|v| v.severity),
    }
}

/// The rule set a run used: the recorded profile name and the rules' hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSetIdentity {
    pub profile_name: Option<String>,
    pub sha256: String,
}

/// The identity of the rules a run uses: the project's own `stored` rules
/// with their profile name, or, when it stores none, the rules the machine's
/// overrides seed.
pub fn rule_set_identity(
    stored: Option<&ProjectRules>,
    machine_severity: &HashMap<RuleKind, Severity>,
    machine_pin_matrix: &HashMap<(u8, u8), Severity>,
) -> RuleSetIdentity {
    let Some(rules) = stored else {
        return RuleSetIdentity {
            profile_name: None,
            sha256: crate::project_rules::seed_from_overrides(machine_severity, machine_pin_matrix)
                .sha256_hex(),
        };
    };
    let layout = rules.layout.as_ref();
    let rule_set = rules_sha256(&rules.erc, &rules.drc, layout);
    let profile_name = (rules.profile.as_ref())
        .filter(|r| !r.name.is_empty())
        .map(|r| profile_label(r, &rule_set));
    // The ERC hash, with the layout rules (#3666) when the project has any:
    // every hash a project without them recorded stays as it was.
    RuleSetIdentity {
        profile_name,
        sha256: rules_sha256(&rules.erc, &DrcRuleSet::default(), layout),
    }
}

/// The record names where the rules came from; only a matching rule-set hash
/// (ERC, DRC and layout) says they still are that profile.
fn profile_label(profile: &RuleProfileRef, rule_set: &str) -> String {
    if profile.sha256.is_empty() || profile.sha256 == rule_set {
        profile.name.clone()
    } else {
        format!("{} (modified)", profile.name)
    }
}

#[cfg(test)]
#[path = "report_facts_tests.rs"]
mod tests;
