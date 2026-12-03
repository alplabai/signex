//! What an ERC run found: the outcome the run job hands back and the result
//! types it carries (#2448). UI-free, so the ERC results can move into the
//! core state (ADR-0006, slice 4b).

use std::collections::HashMap;
use std::path::PathBuf;

pub(crate) type ViolationsByPath = HashMap<PathBuf, Vec<signex_erc::Violation>>;

/// What the job found. Messages are replayed to the Messages panel by the
/// completion handler (the job itself never logs).
#[derive(Debug)]
pub struct ErcRunOutcome {
    pub by_path: ViolationsByPath,
    pub warnings: Vec<String>,
    pub infos: Vec<String>,
    /// The rule set the run used.
    pub rule_set: signex_output::ErcReportRuleSet,
    /// Findings each waived (rule id, net) pair hid in this run (#1581).
    pub waived_hidden: std::collections::BTreeMap<(String, String), usize>,
    /// Findings a per-finding waiver hid (#1285), kept so the panel and the
    /// report still show them as waived.
    pub waived_findings: Vec<WaivedFinding>,
    /// (rule id, objects) of waivers whose finding came back because an
    /// involved object changed.
    pub lapsed_waivers: std::collections::BTreeSet<(String, Vec<String>)>,
    /// Each checked sheet's page frame, closed sheets included, so a
    /// finding's Y shows from that sheet's page origin (#2034).
    pub page_frames: PageFrames,
    /// How many sheets, symbols and nets the run checked, in that order (#85).
    pub checked: [usize; 3],
}

/// Per sheet: the page origin and the paper height shown Y counts from.
pub type PageFrames = HashMap<PathBuf, (signex_types::schematic::PageOrigin, f64)>;

/// A finding a per-finding waiver hid, with the waiver that hid it.
#[derive(Debug, Clone)]
pub struct WaivedFinding {
    pub path: PathBuf,
    pub violation: signex_erc::Violation,
    pub waiver: signex_types::project::ErcWaiver,
}
