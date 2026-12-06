//! What an ERC run found: the outcome the run job hands back, the result
//! types it carries and the run state with the newest results, which are
//! core state (#2448, ADR-0006 slice 4b).

use std::collections::{BTreeMap, BTreeSet, HashMap};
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

/// The ERC run in flight and what the newest applied run found. Reads go
/// through the fields; a handler writes through the `impl DocumentState`
/// methods of `app/state/erc_run.rs`. The waiver draft, the focused row and
/// the active sheet's list stay in the GUI.
#[derive(Debug, Default)]
pub struct ErcRun {
    /// Per-sheet findings, keyed by the sheet's on-disk file path. Run ERC
    /// fills it for every sheet in the project; a live check merges into it.
    pub violations_by_path: ViolationsByPath,
    /// Findings each waived (rule id, net) pair hid in the newest run
    /// (#1581); 0 hidden means the waiver matched nothing (e.g. renamed net).
    pub waived_hidden: BTreeMap<(String, String), usize>,
    /// Findings a per-finding waiver hid in the newest run (#1285).
    pub waived_findings: Vec<WaivedFinding>,
    /// (rule id, objects) of waivers that lapsed in the newest run.
    pub lapsed_waivers: BTreeSet<(String, Vec<String>)>,
    /// The page frame of each sheet the newest run checked (#2034).
    pub page_frames: PageFrames,
    /// Token of the newest run; a finished run applies only if it still
    /// matches (#111).
    pub generation: u64,
    /// A run is in flight; the ERC panel shows "Running…".
    pub running: bool,
    /// `DocumentState::sheet_edit_epoch` when the sheets behind the results
    /// were read; the results are stale once the document is past it.
    pub epoch: u64,
    /// The epoch the newest run read the sheets at, adopted by `epoch` when
    /// that run's results are kept (#1768).
    pub run_epoch: u64,
    /// The rule set the newest run used, for the report header (#1085).
    pub rule_set: Option<signex_output::ErcReportRuleSet>,
}

impl ErcRun {
    /// Start a run on the sheets as they are at `epoch`; the token its result
    /// must bring back. A run still in flight is superseded. The kept results
    /// keep their own epoch until this run's are kept.
    pub fn begin(&mut self, epoch: u64) -> u64 {
        self.run_epoch = epoch;
        self.generation += 1;
        self.running = true;
        self.generation
    }

    /// Run `generation` ended, with or without an outcome. False when a newer
    /// run began or the results were cleared since; nothing changes then.
    pub fn end(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.running = false;
        true
    }

    /// Keep the outcome of the run that just ended. Only a successful,
    /// current run may name its rule set in the report header.
    pub fn keep(&mut self, outcome: &ErcRunOutcome) {
        self.rule_set = Some(outcome.rule_set.clone());
        self.epoch = self.run_epoch;
        self.violations_by_path = outcome.by_path.clone();
        self.waived_hidden = outcome.waived_hidden.clone();
        self.waived_findings = outcome.waived_findings.clone();
        self.lapsed_waivers = outcome.lapsed_waivers.clone();
        self.page_frames = outcome.page_frames.clone();
    }

    /// Drop the per-sheet findings and any run in flight; nothing is stale
    /// at `epoch`.
    pub fn clear(&mut self, epoch: u64) {
        self.generation += 1;
        self.running = false;
        self.epoch = epoch;
        self.violations_by_path.clear();
    }

    /// File a live check's merged findings for the sheet at `path`.
    pub fn file_sheet(&mut self, path: PathBuf, findings: Vec<signex_erc::Violation>) {
        self.violations_by_path.insert(path, findings);
    }

    /// Add the page frames a live check read.
    pub fn add_page_frames(&mut self, frames: &PageFrames) {
        for (path, frame) in frames {
            self.page_frames.insert(path.clone(), *frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_superseded_run_is_refused() {
        let mut erc = ErcRun::default();
        let first = erc.begin(3);
        let second = erc.begin(4);
        assert!(!erc.end(first));
        assert!(erc.running);
        assert!(erc.end(second));
        assert!(!erc.running);
        assert_eq!(erc.run_epoch, 4);
    }

    #[test]
    fn clearing_refuses_the_run_in_flight() {
        let mut erc = ErcRun::default();
        let run = erc.begin(1);
        erc.file_sheet(PathBuf::from("a.snxsch"), Vec::new());
        erc.clear(7);
        assert!(!erc.end(run));
        assert!(!erc.running);
        assert_eq!(erc.epoch, 7);
        assert!(erc.violations_by_path.is_empty());
    }
}
