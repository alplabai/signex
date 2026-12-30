//! What an ERC run found: the outcome the run job hands back, the result
//! types it carries and the run state with the newest results, which are
//! core state (#2448, ADR-0006 slice 4b).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::app::core::project_id::ProjectId;

pub(crate) use signex_erc::project_run::ViolationsByPath;
/// A finding a per-finding waiver hid, with the waiver that hid it.
pub use signex_erc::project_run::WaivedFinding;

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
    /// The sheets the run checked: the project's and every loose open tab.
    pub covered: BTreeSet<PathBuf>,
}

/// Per sheet: the page origin and the paper height shown Y counts from.
pub type PageFrames = HashMap<PathBuf, (signex_types::schematic::PageOrigin, f64)>;

/// The ERC run in flight and what the newest applied run found. Reads go
/// through the fields; a handler writes through the `impl DocumentState`
/// methods of `app/state/erc_run.rs`. The waiver draft and the focused row
/// stay in the GUI. A sheet's findings are a query over `violations_by_path`;
/// the canvas markers and panel rows are GUI copies of it, rebuilt where it
/// changes (docs/architecture/erc-results.md).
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
    /// The project of the sheet in view where the newest run began, in the
    /// main window or an undocked one; `None` for a run on sheets of no
    /// project.
    pub run_project: Option<ProjectId>,
    /// The project the main window showed when the newest run began. It is
    /// `run_project` unless the run began in an undocked window.
    pub run_view: Option<ProjectId>,
    /// The project of the run whose results are kept, adopted from
    /// `run_project` by `keep`; a dropped or failed run leaves it.
    pub kept_project: Option<ProjectId>,
    /// Sheets forgotten while the newest run was out (their project
    /// closed); that run's result does not file them again.
    pub forgotten: BTreeSet<PathBuf>,
    /// The rule set the newest run used, for the report header (#1085).
    pub rule_set: Option<signex_output::ErcReportRuleSet>,
    /// The sheets the newest kept run checked, a loose open tab among them.
    pub covered_sheets: BTreeSet<PathBuf>,
    /// Moves whenever the findings change: a kept run, a live filing, a
    /// forget and a Clear, never a run's start or end. The GUI copies are
    /// keyed by it; `generation` misses live filings.
    pub result_revision: u64,
}

impl ErcRun {
    /// Start a run on the sheets as they are at `epoch`, for `project`, with
    /// `view` in the main window; the token its result must bring back. A
    /// run still in flight is superseded. The kept results keep their own
    /// epoch until this run's are kept.
    pub fn begin(
        &mut self,
        epoch: u64,
        project: Option<ProjectId>,
        view: Option<ProjectId>,
    ) -> u64 {
        self.run_epoch = epoch;
        self.run_project = project;
        self.run_view = view;
        self.forgotten.clear();
        self.generation += 1;
        self.running = true;
        self.generation
    }

    /// Whether the newest run's result may still be kept: its project is
    /// open and the main window shows the project it showed when the run
    /// began, or the run's own project. `is_open` answers for a project id;
    /// `in_view` is the project the main window shows now. A run of no
    /// project is not judged here.
    pub fn lands_in(
        &self,
        is_open: impl Fn(ProjectId) -> bool,
        in_view: Option<ProjectId>,
    ) -> bool {
        let Some(run) = self.run_project else {
            return true;
        };
        let shown = |id: ProjectId| id == run || Some(id) == self.run_view;
        is_open(run) && in_view.is_none_or(shown)
    }

    /// Whether the held results are a result for `sheet` of `project`
    /// (#4387): only then may an empty list read as clean. `owner` names the
    /// project of a filed sheet. A kept run counts for its own project and
    /// for the loose sheets it read; without one, what a live check filed
    /// counts for the project of its sheet.
    pub fn was_run_for(
        &self,
        project: Option<ProjectId>,
        sheet: Option<&Path>,
        owner: impl Fn(&Path) -> Option<ProjectId>,
    ) -> bool {
        if self.violations_by_path.is_empty() {
            return false;
        }
        let kept_run = !self.covered_sheets.is_empty();
        match project {
            Some(_) if kept_run => self.kept_project == project,
            Some(_) => (self.violations_by_path.keys()).any(|filed| owner(filed) == project),
            None if kept_run => sheet.is_none_or(|sheet| self.covered_sheets.contains(sheet)),
            None => sheet.is_none_or(|sheet| self.violations_by_path.contains_key(sheet)),
        }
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
    /// current run may name its rule set in the report header. A sheet
    /// forgotten while the run was out is not filed.
    pub fn keep(&mut self, outcome: &ErcRunOutcome) {
        let forgotten = std::mem::take(&mut self.forgotten);
        self.rule_set = Some(outcome.rule_set.clone());
        self.epoch = self.run_epoch;
        self.kept_project = self.run_project;
        self.violations_by_path = (outcome.by_path.iter())
            .filter(|(path, _)| !forgotten.contains(*path))
            .map(|(path, list)| (path.clone(), list.clone()))
            .collect();
        self.waived_hidden = outcome.waived_hidden.clone();
        self.waived_findings = outcome.waived_findings.clone();
        self.lapsed_waivers = outcome.lapsed_waivers.clone();
        self.page_frames = (outcome.page_frames.iter())
            .filter(|(path, _)| !forgotten.contains(*path))
            .map(|(path, frame)| (path.clone(), *frame))
            .collect();
        self.covered_sheets = (outcome.covered.iter())
            .filter(|path| !forgotten.contains(*path))
            .cloned()
            .collect();
        self.result_revision += 1;
    }

    /// Drop the per-sheet findings and any run in flight; nothing is stale
    /// at `epoch`.
    pub fn clear(&mut self, epoch: u64) {
        self.generation += 1;
        self.running = false;
        self.epoch = epoch;
        self.violations_by_path.clear();
        self.covered_sheets.clear();
        self.forgotten.clear();
        self.result_revision += 1;
    }

    /// Drop the findings and page frames of the sheets `gone`, as when their
    /// project closes; a run still out will not file them. Whether any
    /// finding went.
    pub fn forget_sheets(&mut self, gone: &[PathBuf]) -> bool {
        let before = self.violations_by_path.len();
        self.violations_by_path
            .retain(|path, _| !gone.contains(path));
        self.page_frames.retain(|path, _| !gone.contains(path));
        self.covered_sheets.retain(|path| !gone.contains(path));
        if self.running {
            self.forgotten.extend(gone.iter().cloned());
        }
        let went = self.violations_by_path.len() != before;
        if went {
            self.result_revision += 1;
        }
        went
    }

    /// Drop every held finding, as when the kept run's project closes: the
    /// findings of every sheet it checked (open tabs of other projects too,
    /// so none of them reads as a clean run) and the live-check findings
    /// merged into any tab since, the page frames, the rule set and the
    /// waiver facts. A run still out is not touched.
    pub fn forget_kept_run(&mut self) {
        self.violations_by_path.clear();
        self.page_frames.clear();
        self.covered_sheets.clear();
        self.kept_project = None;
        self.rule_set = None;
        self.waived_hidden.clear();
        self.waived_findings.clear();
        self.lapsed_waivers.clear();
        self.result_revision += 1;
    }

    /// File a live check's merged findings for the sheet at `path`.
    pub fn file_sheet(&mut self, path: PathBuf, findings: Vec<signex_erc::Violation>) {
        self.violations_by_path.insert(path, findings);
        self.result_revision += 1;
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
        let first = erc.begin(3, None, None);
        let second = erc.begin(4, None, None);
        assert!(!erc.end(first));
        assert!(erc.running);
        assert!(erc.end(second));
        assert!(!erc.running);
        assert_eq!(erc.run_epoch, 4);
    }

    #[test]
    fn clearing_refuses_the_run_in_flight() {
        let mut erc = ErcRun::default();
        let run = erc.begin(1, None, None);
        erc.file_sheet(PathBuf::from("a.snxsch"), Vec::new());
        erc.clear(7);
        assert!(!erc.end(run));
        assert!(!erc.running);
        assert_eq!(erc.epoch, 7);
        assert!(erc.violations_by_path.is_empty());
    }

    #[test]
    fn a_run_lands_only_while_its_project_is_open_and_no_other_is_in_view() {
        let (p, q) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let mut erc = ErcRun::default();
        erc.begin(1, Some(p), Some(p));
        let open = |id: ProjectId| id == p || id == q;
        assert!(erc.lands_in(open, Some(p)));
        assert!(erc.lands_in(open, None), "no project in view");
        assert!(!erc.lands_in(open, Some(q)), "another project in view");
        assert!(!erc.lands_in(|id| id == q, None), "its project closed");

        erc.begin(2, None, None);
        assert!(erc.lands_in(|_| false, Some(q)), "a run of no project");
    }

    /// #4363 (Hakan): a run of Q begun in an undocked window, with P in the
    /// main window, lands while the main window still shows P, or Q itself.
    #[test]
    fn a_run_begun_in_another_projects_window_lands_until_the_main_window_switches() {
        let (p, q, r) = (
            ProjectId::test_id(1),
            ProjectId::test_id(2),
            ProjectId::test_id(3),
        );
        let mut erc = ErcRun::default();
        erc.begin(1, Some(q), Some(p));
        let open = |_: ProjectId| true;
        assert!(erc.lands_in(open, Some(p)), "the main window still shows P");
        assert!(erc.lands_in(open, Some(q)), "the main window shows Q");
        assert!(!erc.lands_in(open, Some(r)), "the main window switched");
        assert!(!erc.lands_in(|id| id == p, Some(p)), "Q closed");
    }

    #[test]
    fn forgetting_sheets_drops_their_findings_and_frames_only() {
        let (a, b) = (PathBuf::from("a.snxsch"), PathBuf::from("b.snxsch"));
        let mut erc = ErcRun::default();
        erc.file_sheet(a.clone(), Vec::new());
        erc.file_sheet(b.clone(), Vec::new());
        let frame = (signex_types::schematic::PageOrigin::default(), 100.0);
        erc.page_frames.insert(a.clone(), frame);
        erc.page_frames.insert(b.clone(), frame);
        let generation = erc.generation;

        assert!(erc.forget_sheets(std::slice::from_ref(&a)));
        assert!(!erc.violations_by_path.contains_key(&a));
        assert!(!erc.page_frames.contains_key(&a));
        assert!(erc.violations_by_path.contains_key(&b));
        assert!(erc.page_frames.contains_key(&b));
        assert_eq!(erc.generation, generation, "no run token is taken");
        assert!(erc.forgotten.is_empty(), "no run was out");
        assert!(
            !erc.forget_sheets(std::slice::from_ref(&a)),
            "nothing left to drop"
        );
    }

    fn outcome_on(paths: &[&PathBuf]) -> ErcRunOutcome {
        let frame = (signex_types::schematic::PageOrigin::default(), 100.0);
        ErcRunOutcome {
            by_path: paths.iter().map(|p| ((*p).clone(), Vec::new())).collect(),
            warnings: Vec::new(),
            infos: Vec::new(),
            rule_set: signex_output::ErcReportRuleSet {
                profile_name: None,
                sha256: String::new(),
                rule_source: None,
                rule_source_note: None,
            },
            waived_hidden: BTreeMap::new(),
            waived_findings: Vec::new(),
            lapsed_waivers: BTreeSet::new(),
            page_frames: paths.iter().map(|p| ((*p).clone(), frame)).collect(),
            checked: [paths.len(), 0, 0],
            covered: paths.iter().map(|p| (*p).clone()).collect(),
        }
    }

    /// #4198 (Hakan): the GUI copies are keyed by a result revision that a
    /// kept run, a live filing, a forget and a Clear move, and that a run's
    /// start, a superseded or refused run and a forget of nothing leave.
    #[test]
    fn the_result_revision_moves_only_when_the_findings_change() {
        let (a, b) = (PathBuf::from("a.snxsch"), PathBuf::from("b.snxsch"));
        let mut erc = ErcRun::default();
        let mut seen = erc.result_revision;
        let mut moved = |erc: &ErcRun| {
            let now = erc.result_revision;
            let did = now != seen;
            seen = now;
            did
        };

        let first = erc.begin(1, None, None);
        let second = erc.begin(2, None, None);
        assert!(!erc.end(first));
        assert!(!moved(&erc), "a run's start and a refused end");
        assert!(erc.end(second));
        assert!(!moved(&erc), "a run's end alone");
        erc.keep(&outcome_on(&[&a, &b]));
        assert!(moved(&erc), "a kept run");
        assert_eq!(erc.covered_sheets, BTreeSet::from([a.clone(), b.clone()]));

        erc.file_sheet(a.clone(), Vec::new());
        assert!(moved(&erc), "a live filing, even of the same list");
        assert!(!erc.forget_sheets(&[PathBuf::from("c.snxsch")]));
        assert!(!moved(&erc), "a forget of nothing filed");
        assert!(erc.forget_sheets(std::slice::from_ref(&b)));
        assert!(moved(&erc), "a forget");
        assert!(!erc.covered_sheets.contains(&b));

        erc.clear(3);
        assert!(moved(&erc), "a Clear");
        assert!(erc.covered_sheets.is_empty());
        erc.clear(3);
        assert!(
            moved(&erc),
            "every Clear, so a copy built before it is refused"
        );
    }

    /// #4387: whose results the held ones are, for a kept run of P that also
    /// read a loose sheet, and for a live check of P's sheet and a loose one.
    #[test]
    fn held_results_count_only_for_their_project_and_their_loose_sheets() {
        let (p, q) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let [of_p, loose, unread] =
            ["p.snxsch", "loose.snxsch", "unread.snxsch"].map(PathBuf::from);
        let owner = |sheet: &Path| (sheet == of_p).then_some(p);

        let mut kept = ErcRun::default();
        assert!(!kept.was_run_for(Some(p), None, owner), "nothing held");
        assert!(!kept.was_run_for(None, None, owner), "nothing held");
        let run = kept.begin(1, Some(p), Some(p));
        assert!(kept.end(run));
        kept.keep(&outcome_on(&[&of_p, &loose]));
        let mut live = ErcRun::default();
        live.file_sheet(of_p.clone(), Vec::new());
        live.file_sheet(loose.clone(), Vec::new());

        for (held, erc) in [("a kept run", &kept), ("a live check", &live)] {
            let counts = |project, sheet| erc.was_run_for(project, sheet, owner);
            assert!(counts(Some(p), Some(of_p.as_path())), "{held}: P");
            assert!(!counts(Some(q), None), "{held}: Q");
            assert!(counts(None, Some(loose.as_path())), "{held}: read");
            assert!(!counts(None, Some(unread.as_path())), "{held}: not read");
            assert!(counts(None, None), "{held}: no project, no sheet in view");
        }

        kept.file_sheet(unread.clone(), Vec::new());
        let of_q = |sheet: &Path| (sheet == unread).then_some(q);
        assert!(
            !kept.was_run_for(Some(q), None, of_q),
            "a live check of Q beside P's kept run"
        );
    }

    #[test]
    fn a_sheet_forgotten_while_a_run_is_out_is_not_filed_by_it() {
        let (a, b) = (PathBuf::from("a.snxsch"), PathBuf::from("b1.snxsch"));
        let mut erc = ErcRun::default();
        let run = erc.begin(1, None, None);
        assert!(!erc.forget_sheets(std::slice::from_ref(&b)), "none filed");
        assert!(erc.end(run));
        erc.keep(&outcome_on(&[&a, &b]));

        assert!(erc.violations_by_path.contains_key(&a));
        assert!(!erc.violations_by_path.contains_key(&b), "b1 stays out");
        assert!(!erc.page_frames.contains_key(&b));
        assert!(erc.forgotten.is_empty(), "spent by the keep");

        let next = erc.begin(2, None, None);
        assert!(erc.end(next));
        erc.keep(&outcome_on(&[&a, &b]));
        assert!(
            erc.violations_by_path.contains_key(&b),
            "a new run files it"
        );
    }

    /// #4363 (Hakan): the kept results name their own project; a newer run
    /// of another project that never lands leaves it.
    #[test]
    fn the_kept_project_is_the_kept_runs_not_the_newest_started() {
        let (p, q) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let mut erc = ErcRun::default();
        let run = erc.begin(1, Some(p), Some(p));
        assert!(erc.end(run));
        erc.keep(&outcome_on(&[]));
        assert_eq!(erc.kept_project, Some(p));

        let dropped = erc.begin(2, Some(q), Some(q));
        assert!(erc.end(dropped));
        assert_eq!(erc.run_project, Some(q));
        assert_eq!(erc.kept_project, Some(p), "a run not kept leaves it");
    }

    #[test]
    fn forgetting_the_kept_run_drops_its_findings_rule_set_and_waiver_facts() {
        let b1 = PathBuf::from("b1.snxsch");
        let mut erc = ErcRun::default();
        let run = erc.begin(1, None, None);
        assert!(erc.end(run));
        let mut outcome = outcome_on(&[&b1]);
        outcome.waived_hidden.insert(("r".into(), "n".into()), 2);
        outcome.lapsed_waivers.insert(("r".into(), Vec::new()));
        erc.keep(&outcome);
        assert!(erc.rule_set.is_some());
        assert!(erc.violations_by_path.contains_key(&b1));

        erc.forget_kept_run();
        assert!(erc.violations_by_path.is_empty(), "no sheet reads as clean");
        assert!(erc.page_frames.is_empty());
        assert!(erc.covered_sheets.is_empty());
        assert!(erc.kept_project.is_none());
        assert!(erc.rule_set.is_none());
        assert!(erc.waived_hidden.is_empty());
        assert!(erc.waived_findings.is_empty());
        assert!(erc.lapsed_waivers.is_empty());
    }
}
