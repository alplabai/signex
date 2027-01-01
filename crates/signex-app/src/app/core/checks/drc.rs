//! The design-rule check of a board (#2222): the run in flight and the last
//! report, kept until a newer run replaces it. Core state (ADR-0006, slice
//! 4b, #2449); the DRC panel's filter and waiver draft stay in the GUI.
//!
//! The check itself is `pcb_geom`'s; the run is a background task (see
//! `handlers/pcb_drc.rs`) and this holds only what its result needs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_drc::DrcReport;
use signex_types::net_class::NetClass;
use signex_types::output_job::CheckedRules;

/// What a run was started on: the board, its revision and the net classes
/// of its project, which live outside the board.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DrcInput {
    pub path: PathBuf,
    pub revision: u64,
    pub net_classes: Vec<NetClass>,
    /// The rules the run applies (#4259), which live outside the board too.
    /// `None` when not known: then a rules edit does not make it stale.
    pub rules: Option<CheckedRules>,
}

/// A finished run: the report and what it was run on.
#[derive(Debug)]
pub struct DrcDone {
    /// The board document and its revision when the run began.
    pub path: PathBuf,
    pub revision: u64,
    /// The project's net classes the run read (#2399): an edit of them
    /// leaves the board's revision alone but makes the report stale.
    pub net_classes: Vec<NetClass>,
    /// The rules the run applied (#4259): an edit of the project's rules or
    /// of this machine's profile leaves the board alone but makes the
    /// report stale.
    pub rules: Option<CheckedRules>,
    pub report: DrcReport,
    /// Net names of that board, by number, for the rows.
    pub net_names: BTreeMap<u32, String>,
    /// When the result landed, read once in `update` (#2460): the status
    /// bar's "N min ago" and the DRC popover's "last run" time.
    pub finished_at: SystemTime,
}

impl DrcDone {
    /// Whether the board (now at `revision`), its project's net classes or
    /// the rules a check of it applies (now `rules`) changed since the run.
    pub fn is_stale(&self, revision: u64, net_classes: &[NetClass], rules: &CheckedRules) -> bool {
        self.is_board_stale(revision, net_classes)
            || self.rules.as_ref().is_some_and(|ran| ran != rules)
    }

    /// Whether the board (now at `revision`) or its project's net classes
    /// changed since the run, leaving the rules out: for a reader that
    /// judges a rules edit rule by rule, as the Rules tab does.
    pub fn is_board_stale(&self, revision: u64, net_classes: &[NetClass]) -> bool {
        self.revision != revision || self.net_classes.as_slice() != net_classes
    }

    /// How many edits the board at `revision` had since the run. A board
    /// engine takes one revision per edit, undo or redo, so the difference
    /// counts those steps; a board read again from disk starts a new engine
    /// at a fresh revision, which counts as more edits than were made.
    pub fn edits_since(&self, revision: u64) -> u64 {
        revision.saturating_sub(self.revision)
    }
}

#[derive(Debug, Default)]
pub struct PcbDrc {
    generation: u64,
    /// What the run in flight began on.
    target: Option<DrcInput>,
    running: bool,
    /// Whether the run in flight was begun by a `check_drc` (#4093), which
    /// a person's Run DRC supersedes rather than waits for.
    by_check: bool,
    done: Option<DrcDone>,
}

impl PcbDrc {
    /// Start a run; the number to hand back to [`Self::finish`]. A run still
    /// in flight is superseded: its result will be refused.
    pub fn begin(&mut self, input: DrcInput) -> u64 {
        self.generation += 1;
        self.target = Some(input);
        self.running = true;
        self.by_check = false;
        self.generation
    }

    /// [`Self::begin`] for a run a `check_drc` starts (#4093).
    pub fn begin_check(&mut self, input: DrcInput) -> u64 {
        let generation = self.begin(input);
        self.by_check = true;
        generation
    }

    /// Keep the result of run `generation`, landed at `finished_at`. False
    /// when a newer run was begun since, in which case nothing changes.
    pub fn finish(
        &mut self,
        generation: u64,
        report: DrcReport,
        net_names: BTreeMap<u32, String>,
        finished_at: SystemTime,
    ) -> bool {
        let Some(input) = self
            .target
            .clone()
            .filter(|_| generation == self.generation)
        else {
            return false;
        };
        self.running = false;
        self.done = Some(DrcDone {
            path: input.path,
            revision: input.revision,
            net_classes: input.net_classes,
            rules: input.rules,
            report,
            net_names,
            finished_at,
        });
        true
    }

    /// The run `generation` could not produce a report; the last report
    /// stays. False when a newer run was begun since.
    pub fn abandon(&mut self, generation: u64) -> bool {
        let current = generation == self.generation;
        if current {
            self.running = false;
        }
        current
    }

    /// Whether a run on the board at `path` is in flight.
    pub fn is_running_for(&self, path: &Path) -> bool {
        self.running && self.target.as_ref().is_some_and(|t| t.path == path)
    }

    /// Whether a Run DRC, not a check, of the board at `path` is in
    /// flight: a Run DRC waits only for another Run DRC (#4093).
    pub fn is_run_drc_running_for(&self, path: &Path) -> bool {
        !self.by_check && self.is_running_for(path)
    }

    /// The last report, if it is for the board at `path`.
    pub fn done_for(&self, path: &Path) -> Option<&DrcDone> {
        self.done.as_ref().filter(|d| d.path == path)
    }

    /// The last report, whichever board it is for.
    pub fn last(&self) -> Option<&DrcDone> {
        self.done.as_ref()
    }

    /// The number of the last run begun; with [`Self::is_running_for`] it
    /// changes whenever a run begins, lands or is abandoned.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The board at `path` went from revision `from` to `to` by an edit DRC
    /// does not read (a waiver): a report of revision `from` stays current.
    pub fn carry_revision(&mut self, path: &Path, from: u64, to: u64) {
        if let Some(done) = self
            .done
            .as_mut()
            .filter(|d| d.path == path && d.revision == from)
        {
            done.revision = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::output_job::RulesSource;

    fn report() -> DrcReport {
        DrcReport {
            rules: signex_drc::DrcRules::new(1),
            violations: Vec::new(),
            skipped: Vec::new(),
            skipped_keepouts: Vec::new(),
            skipped_drawings: Vec::new(),
            edge_unchecked: None,
            failed_fills: Vec::new(),
            unbuildable_pads: Vec::new(),
            unbuildable_openings: Vec::new(),
            unmeasured_lengths: Vec::new(),
            pending_strings: 0,
            mask_strings: Vec::new(),
            stale_stock_lands: Vec::new(),
            source_fills: Vec::new(),
            unknown_layers: Vec::new(),
        }
    }

    fn input(path: &str, revision: u64) -> DrcInput {
        DrcInput {
            path: PathBuf::from(path),
            revision,
            net_classes: Vec::new(),
            rules: Some(rules(RulesSource::Project, None)),
        }
    }

    /// The rules from `source`, with the rule text `dsl`.
    fn rules(source: RulesSource, dsl: Option<&str>) -> CheckedRules {
        let set = signex_types::project::DrcRuleSet {
            dsl: dsl.map(str::to_string),
            ..Default::default()
        };
        CheckedRules::of(source, &set)
    }

    /// #2399: the report goes stale when the board moves on or when the
    /// net classes it read change, though the board's revision does not.
    #[test]
    fn a_net_class_edit_makes_the_report_stale() {
        let mut drc = PcbDrc::default();
        assert!(run(&mut drc, "a.snxpcb"));
        let done = drc.done_for(Path::new("a.snxpcb")).unwrap();
        let same = rules(RulesSource::Project, None);
        assert!(!done.is_stale(1, &[], &same));
        assert!(done.is_stale(2, &[], &same));
        assert!(done.is_stale(1, &[NetClass::named("Power".to_string())], &same));
    }

    /// #4259: an edit of the rules, or rules from elsewhere, make the
    /// report stale though the board and its net classes are unchanged; a
    /// run whose rules are not known is judged without them.
    #[test]
    fn a_rules_edit_makes_the_report_stale() {
        let mut drc = PcbDrc::default();
        assert!(run(&mut drc, "a.snxpcb"));
        let done = drc.done_for(Path::new("a.snxpcb")).unwrap();
        let edited = rules(RulesSource::Project, Some("rule gap { clearance 0.3mm }"));
        assert!(done.is_stale(1, &[], &edited));
        let profile = rules(RulesSource::MachineProfile, None);
        assert!(done.is_stale(1, &[], &profile));
        let generation = drc.begin(DrcInput {
            rules: None,
            ..input("a.snxpcb", 1)
        });
        assert!(drc.finish(generation, report(), BTreeMap::new(), LANDED));
        let unknown = drc.done_for(Path::new("a.snxpcb")).unwrap();
        assert!(!unknown.is_stale(1, &[], &edited));
    }

    /// When the test runs land.
    const LANDED: SystemTime = SystemTime::UNIX_EPOCH;

    fn run(drc: &mut PcbDrc, path: &str) -> bool {
        let generation = drc.begin(input(path, 1));
        drc.finish(generation, report(), BTreeMap::new(), LANDED)
    }

    /// #2460: the run keeps when it landed, and counts the board's edits
    /// since by its revision.
    #[test]
    fn a_finished_run_keeps_its_time_and_counts_the_edits_since() {
        let mut drc = PcbDrc::default();
        let generation = drc.begin(input("a.snxpcb", 4));
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(90);
        assert!(drc.finish(generation, report(), BTreeMap::new(), at));
        let done = drc.done_for(Path::new("a.snxpcb")).unwrap();
        assert_eq!(done.finished_at, at);
        assert_eq!(done.edits_since(4), 0);
        assert_eq!(done.edits_since(6), 2);
        assert_eq!(done.edits_since(3), 0, "never below zero");
    }

    #[test]
    fn a_superseded_run_is_refused() {
        let mut drc = PcbDrc::default();
        let first = drc.begin(input("a.snxpcb", 1));
        let second = drc.begin(input("a.snxpcb", 2));
        assert!(!drc.finish(first, report(), BTreeMap::new(), LANDED));
        let a = Path::new("a.snxpcb");
        assert!(drc.is_running_for(a) && drc.done_for(a).is_none());
        assert!(!drc.is_running_for(Path::new("b.snxpcb")));
        assert!(drc.finish(second, report(), BTreeMap::new(), LANDED));
        assert!(!drc.is_running_for(a));
        assert_eq!(
            drc.done_for(Path::new("a.snxpcb")).map(|d| d.revision),
            Some(2)
        );
    }

    /// #4093: a Run DRC waits for a Run DRC in flight, not for a check,
    /// and a run begun after a check supersedes it.
    #[test]
    fn a_run_drc_waits_only_for_a_run_drc() {
        let mut drc = PcbDrc::default();
        let a = Path::new("a.snxpcb");
        let check = drc.begin_check(input("a.snxpcb", 1));
        assert!(drc.is_running_for(a));
        assert!(!drc.is_run_drc_running_for(a));
        let run = drc.begin(input("a.snxpcb", 2));
        assert!(drc.is_run_drc_running_for(a));
        assert!(!drc.is_run_drc_running_for(Path::new("b.snxpcb")));
        assert!(!drc.finish(check, report(), BTreeMap::new(), LANDED));
        assert!(drc.finish(run, report(), BTreeMap::new(), LANDED));
        assert!(!drc.is_running_for(a) && !drc.is_run_drc_running_for(a));
        assert_eq!(drc.done_for(a).map(|d| d.revision), Some(2));
    }

    #[test]
    fn the_report_belongs_to_its_board() {
        let mut drc = PcbDrc::default();
        assert!(run(&mut drc, "a.snxpcb"));
        assert!(drc.done_for(Path::new("a.snxpcb")).is_some());
        assert!(drc.done_for(Path::new("b.snxpcb")).is_none());
    }

    /// #2399: a waiver moves the board's revision; the report of the
    /// revision before it stays current, any other is left stale.
    #[test]
    fn a_waiver_keeps_the_report_current() {
        let mut drc = PcbDrc::default();
        assert!(run(&mut drc, "a.snxpcb"));
        let a = Path::new("a.snxpcb");
        drc.carry_revision(a, 1, 2);
        assert_eq!(drc.done_for(a).map(|d| d.revision), Some(2));
        drc.carry_revision(a, 5, 6);
        assert_eq!(drc.done_for(a).map(|d| d.revision), Some(2));
        drc.carry_revision(Path::new("b.snxpcb"), 2, 3);
        assert_eq!(drc.done_for(a).map(|d| d.revision), Some(2));
    }

    #[test]
    fn an_abandoned_run_keeps_the_last_report() {
        let mut drc = PcbDrc::default();
        assert!(run(&mut drc, "a.snxpcb"));
        let next = drc.begin(input("a.snxpcb", 2));
        assert!(drc.abandon(next));
        assert!(!drc.is_running_for(Path::new("a.snxpcb")));
        assert!(drc.done_for(Path::new("a.snxpcb")).is_some());
        assert!(!drc.abandon(next - 1));
    }
}
