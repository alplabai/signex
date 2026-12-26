//! The result of a design check run on demand (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157):
//! one shape for every check (`check_erc`, `check_drc` and
//! `check_requirements`, #2339). What only one check knows goes in a
//! finding's `evidence`. Shape and
//! rules: `docs/CLI.md`, "Checks on demand".

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use crate::violation::Severity;

mod requirement_scope;
mod run_name;
mod verdict;

pub use requirement_scope::{RequirementNote, RequirementReads};
pub use run_name::{BOM_RUN, DRC_RUN, ERC_RUN, run_warning, warning_run};
pub use verdict::{RequirementVerdict, VerdictStatus};

/// One finding of a check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Finding {
    /// The rule that fired, as the check names it (`builtin::unused_pin`).
    pub rule: String,
    pub severity: Severity,
    pub message: String,
    /// What the check knows about the finding beyond the fields every check
    /// has (a location, a net); an object, by the check's own field names.
    pub evidence: Value,
    /// The ids of the objects the finding is about.
    pub items: Vec<String>,
    /// The document the finding is filed under.
    pub sheet: String,
    /// The same text for the same finding in every run, unique within a
    /// report's `findings` and within its `waived` (not across the two).
    pub key: String,
}

/// A finding a waiver hides, and that waiver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WaivedFinding {
    pub finding: Finding,
    pub waiver: Value,
}

/// What changed since an earlier run of the same check (#4158). A side is
/// exact only when the run it rests on covered everything: `new` needs a
/// complete earlier run, `gone` a complete current one. An uncertain side
/// is `null` and its keys move to `unconfirmed` or `unobserved`, and
/// `coverage` says why. Comparing two complete runs answers `{run, new,
/// gone}` exactly as before. See `docs/CLI.md`, "Checks on demand".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BaselineDiff {
    /// The earlier run.
    pub run: u64,
    /// Keys of this run's findings that the earlier run did not have;
    /// `None` (`null`) when the earlier run was incomplete.
    pub new: Option<Vec<String>>,
    /// Keys the earlier run had and this one does not; `None` (`null`) when
    /// this run was incomplete.
    pub gone: Option<Vec<String>>,
    /// When `new` is `None`: the keys it would list, which the incomplete
    /// earlier run may have missed rather than not had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<Vec<String>>,
    /// When `gone` is `None`: the keys it would list, which this incomplete
    /// run may not have looked for rather than not found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unobserved: Option<Vec<String>>,
    /// Present exactly when either run was incomplete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<BaselineCoverage>,
}

/// Why a comparison is not exact, in the words of #4141's `drc_coverage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BaselineCoverage {
    pub status: BaselineStatus,
    /// Whether `new` is established (the earlier run was complete).
    pub novelty: Certainty,
    /// Whether `gone` is established (this run was complete).
    pub resolution: Certainty,
    /// What each run did not cover: the earlier run's gaps, then this one's.
    pub reasons: Vec<BaselineGap>,
}

/// The coverage of a comparison that has an uncertain side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum BaselineStatus {
    Incomplete,
}

/// Whether one side of a comparison is established.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Certainty {
    Certain,
    Uncertain,
}

/// Which run of a comparison a gap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ComparisonPass {
    /// The earlier run, the one `baseline=` names.
    Baseline,
    /// This run.
    Current,
}

/// A part of the design one run of a comparison did not cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BaselineGap {
    pub pass: ComparisonPass,
    pub code: String,
    pub message: String,
}

/// What a later run needs of a kept run to compare with it: its finding
/// keys and what it did not cover ([`CheckReport::coverage_gaps`]), so an
/// incomplete run is never taken for a complete baseline (#4158). The
/// default is a complete run with no findings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptBaseline {
    keys: Vec<String>,
    gaps: Vec<CoverageGap>,
}

impl KeptBaseline {
    /// A run with findings `keys` that did not cover `gaps`.
    pub fn new(keys: Vec<String>, gaps: Vec<CoverageGap>) -> Self {
        Self { keys, gaps }
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    pub fn gaps(&self) -> &[CoverageGap] {
        &self.gaps
    }

    pub fn is_complete(&self) -> bool {
        self.gaps.is_empty()
    }

    /// Whether an incremental check may reuse this run's results: only a
    /// complete run's. A check that would start from a kept one asks this
    /// first (#4139), and checks everything afresh when it is false.
    pub fn is_reuse_eligible(&self) -> bool {
        self.is_complete()
    }
}

/// A part of the design a run did not cover, typed for a reader that must
/// not parse `warnings` (#4141): the catalog id of the note that says so
/// (`drc-note-pour-not-filled`), or [`UNCLASSIFIED_GAP`], and its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageGap {
    pub code: String,
    pub message: String,
}

/// The code of a gap whose note has no catalog id.
pub const UNCLASSIFIED_GAP: &str = "unclassified";

/// One run of a check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CheckReport {
    /// Which check ran (`erc`).
    pub check: String,
    /// This run's id; a later run names it as its baseline.
    pub run: u64,
    pub findings: Vec<Finding>,
    pub waived: Vec<WaivedFinding>,
    /// Waivers that no longer hide their finding: it changed since it was
    /// waived, and it is in `findings` again (or in `waived`, when another
    /// waiver, such as a net waiver, hides it).
    pub lapsed: Vec<Value>,
    /// What the check could not do completely (a sheet it could not read).
    pub warnings: Vec<String>,
    /// Whether the run skipped a part of the design (a sheet not read, a
    /// rules file not loaded): true exactly when `warnings` has an entry
    /// that is not one of `cautions` (#3919), so a script need not parse
    /// `warnings` (#3887).
    #[serde(default)]
    pub incomplete: bool,
    /// The entries of `warnings` that warn about the rules the run used (a
    /// DRC rule that lowers a clearance, or one below the fab floor), not
    /// about a part it skipped: Validate lists them as warnings, not errors
    /// (#3919). Not serialised, so the JSON keeps its fields: a report read
    /// back from JSON has none, and every warning counts as an error again
    /// (the safe side).
    #[serde(skip)]
    pub cautions: Vec<String>,
    /// The entries of `warnings` that say the run skipped a part, each with
    /// the code of its note, for a check that types them (DRC, #4141); never
    /// a caution. Not in the JSON, like `cautions`: a report without them
    /// reads its skipped warnings as [`UNCLASSIFIED_GAP`]s
    /// ([`Self::coverage_gaps`]).
    #[serde(skip)]
    pub gaps: Vec<CoverageGap>,
    /// The entries of `warnings` that only the requirements read, each with
    /// the requirement it is about: the requirement checks' own notes and
    /// what the BOM could not prepare (#3937). The Design Checklist's ERC
    /// and DRC links leave them out; they still make the report
    /// `incomplete`. Not in the JSON, like `cautions`.
    #[serde(skip)]
    pub requirement_notes: Vec<RequirementNote>,
    /// What each requirement the report checked reads: its runs and the
    /// BOM (#3937). Not in the JSON.
    #[serde(skip)]
    pub requirement_reads: Vec<RequirementReads>,
    /// The runs this report made of other checks ([`ERC_RUN`],
    /// [`DRC_RUN`]) and whether it built the BOM ([`BOM_RUN`]), for the
    /// requirement checks: a one-item Run check replaces the warnings of
    /// exactly these (#3937). Not in the JSON.
    #[serde(skip)]
    pub made_runs: Vec<String>,
    /// The rules the run used, as the check names them (for ERC: where the
    /// rule set came from, its profile and its hash).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_set: Option<Value>,
    /// The rules the run checked that raised no finding, for a check that
    /// lists them (the requirement checks, #2339); left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<String>,
    /// One verdict per requirement, in list order, for the requirement
    /// checks (#3066); left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verdicts: Vec<RequirementVerdict>,
    /// Present when the run was compared with an earlier one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineDiff>,
}

impl CheckReport {
    /// A report of `check`, run 0 until it is numbered. Findings are put in
    /// one order whatever order the check gave them in: by sheet, then
    /// errors, warnings and info, then rule, message, key and evidence. A key
    /// that repeats then gets `#2`, `#3`, … in that order, so every key is
    /// unique and the same findings get the same keys.
    pub fn new(
        check: &str,
        findings: Vec<Finding>,
        waived: Vec<WaivedFinding>,
        lapsed: Vec<Value>,
        warnings: Vec<String>,
    ) -> Self {
        let mut findings = findings;
        findings.sort_by_cached_key(order);
        unique_keys(findings.iter_mut());
        let mut waived = waived;
        waived.sort_by_cached_key(|w| order(&w.finding));
        unique_keys(waived.iter_mut().map(|w| &mut w.finding));
        Self {
            check: check.to_string(),
            run: 0,
            findings,
            waived,
            lapsed,
            incomplete: !warnings.is_empty(),
            warnings,
            cautions: Vec::new(),
            gaps: Vec::new(),
            requirement_notes: Vec::new(),
            requirement_reads: Vec::new(),
            made_runs: Vec::new(),
            rule_set: None,
            passed: Vec::new(),
            verdicts: Vec::new(),
            baseline: None,
        }
    }

    /// This report listing the rules it checked that raised no finding.
    pub fn with_passed(self, passed: Vec<String>) -> Self {
        Self { passed, ..self }
    }

    /// This report marking `notes`, entries of its `warnings`, as the
    /// requirements' own ([`Self::requirement_notes`]).
    pub fn with_requirement_notes(self, notes: Vec<RequirementNote>) -> Self {
        Self {
            requirement_notes: notes,
            ..self
        }
    }

    /// This report saying what each requirement it checked reads
    /// ([`Self::requirement_reads`]).
    pub fn with_requirement_reads(self, reads: Vec<RequirementReads>) -> Self {
        Self {
            requirement_reads: reads,
            ..self
        }
    }

    /// Does requirement `id` read `run` ([`ERC_RUN`], [`DRC_RUN`],
    /// [`BOM_RUN`])? True when the report does not say what it reads, the
    /// safe side.
    pub fn requirement_reads_run(&self, id: &str, run: &str) -> bool {
        self.requirement_reads
            .iter()
            .find(|reads| reads.id == id)
            .is_none_or(|reads| reads.runs.iter().any(|read| read == run))
    }

    /// The requirement note that is `warning`, if it is one.
    pub fn requirement_note(&self, warning: &str) -> Option<&RequirementNote> {
        self.requirement_notes
            .iter()
            .find(|note| note.text == warning)
    }

    /// This report naming the runs of other checks it made
    /// ([`Self::made_runs`]).
    pub fn with_made_runs(self, runs: Vec<String>) -> Self {
        Self {
            made_runs: runs,
            ..self
        }
    }

    /// This report marking `cautions`, entries of its `warnings`, as
    /// warnings about the rules chosen; it is `incomplete` only when another
    /// entry is left.
    pub fn with_cautions(self, cautions: Vec<String>) -> Self {
        let report = Self { cautions, ..self };
        Self {
            incomplete: report.skipped_part_count() > 0,
            ..report
        }
    }

    /// How many entries of `warnings` say the run skipped a part: those
    /// not matched by an entry of `cautions`, each caution matching one
    /// equal warning. Validate counts each as an error.
    pub fn skipped_part_count(&self) -> usize {
        self.skipped_parts()
            .iter()
            .filter(|&&skipped| skipped)
            .count()
    }

    /// One flag per entry of `warnings`, in order: true when it says the
    /// run skipped a part, false for a caution. Each caution matches the
    /// first equal warning not matched yet.
    pub fn skipped_parts(&self) -> Vec<bool> {
        let mut cautions: Vec<&String> = self.cautions.iter().collect();
        self.warnings
            .iter()
            .map(
                |warning| match cautions.iter().position(|caution| *caution == warning) {
                    Some(at) => {
                        cautions.swap_remove(at);
                        false
                    }
                    None => true,
                },
            )
            .collect()
    }

    /// The entries of `warnings` that say the run skipped a part, in order
    /// ([`Self::skipped_parts`] true).
    pub fn skipped_warnings(&self) -> Vec<&str> {
        self.warnings
            .iter()
            .zip(self.skipped_parts())
            .filter(|(_, skipped)| *skipped)
            .map(|(warning, _)| warning.as_str())
            .collect()
    }

    /// This report typing what it did not cover ([`Self::gaps`]).
    pub fn with_gaps(self, gaps: Vec<CoverageGap>) -> Self {
        Self { gaps, ..self }
    }

    /// What the run did not cover: [`Self::gaps`], then each of
    /// [`Self::skipped_warnings`] no gap types (each gap matching one equal
    /// warning) as an [`UNCLASSIFIED_GAP`], so an untyped skip is never read
    /// as complete and none is counted twice. A caution is never a gap.
    pub fn coverage_gaps(&self) -> Vec<CoverageGap> {
        let mut untyped = self.skipped_warnings();
        for gap in &self.gaps {
            if let Some(at) = untyped.iter().position(|w| *w == gap.message) {
                untyped.remove(at);
            }
        }
        let unclassified = untyped.into_iter().map(|warning| CoverageGap {
            code: UNCLASSIFIED_GAP.to_string(),
            message: warning.to_string(),
        });
        self.gaps.iter().cloned().chain(unclassified).collect()
    }

    /// This report with one verdict per requirement.
    pub fn with_verdicts(self, verdicts: Vec<RequirementVerdict>) -> Self {
        Self { verdicts, ..self }
    }

    /// This report naming the rules its run used.
    pub fn with_rule_set(self, rule_set: Value) -> Self {
        Self {
            rule_set: Some(rule_set),
            ..self
        }
    }

    /// The keys of the findings, in report order.
    pub fn keys(&self) -> Vec<String> {
        self.findings.iter().map(|f| f.key.clone()).collect()
    }

    /// What a later run needs of this one to compare with it.
    pub fn kept_baseline(&self) -> KeptBaseline {
        KeptBaseline::new(self.keys(), self.coverage_gaps())
    }

    /// This report compared with the run `run`, kept as `earlier` (#4158):
    /// `new` only when `earlier` was complete and `gone` only when this run
    /// is, else `null` with the keys under `unconfirmed` or `unobserved`
    /// and the reasons in `coverage`.
    pub fn compared_with(self, run: u64, earlier: &KeptBaseline) -> Self {
        let now: BTreeSet<&String> = self.findings.iter().map(|f| &f.key).collect();
        let before: BTreeSet<&String> = earlier.keys.iter().collect();
        let new: Vec<String> = (self.findings.iter())
            .filter(|f| !before.contains(&f.key))
            .map(|f| f.key.clone())
            .collect();
        let gone: Vec<String> = (earlier.keys.iter())
            .filter(|key| !now.contains(key))
            .cloned()
            .collect();
        let current = self.coverage_gaps();
        let novelty_certain = earlier.is_complete();
        let resolution_certain = current.is_empty();
        let coverage = (!novelty_certain || !resolution_certain).then(|| BaselineCoverage {
            status: BaselineStatus::Incomplete,
            novelty: certainty(novelty_certain),
            resolution: certainty(resolution_certain),
            reasons: baseline_gaps(ComparisonPass::Baseline, &earlier.gaps)
                .chain(baseline_gaps(ComparisonPass::Current, &current))
                .collect(),
        });
        let (new, unconfirmed) = established(novelty_certain, new);
        let (gone, unobserved) = established(resolution_certain, gone);
        let diff = BaselineDiff {
            run,
            new,
            gone,
            unconfirmed,
            unobserved,
            coverage,
        };
        Self {
            baseline: Some(diff),
            ..self
        }
    }
}

/// A per-finding waiver as a waiver object of a report, one shape for every
/// check (#2307): `kind`, `rule_id`, `fingerprint` and `reason`, plus the
/// check's own fields in `extra` (ERC's objects, DRC's key).
/// A shared field wins over a same-named key in `extra`.
pub fn finding_waiver_json(
    rule_id: &str,
    fingerprint: &str,
    reason: &str,
    extra: Map<String, Value>,
) -> Value {
    let mut out = extra;
    out.insert("kind".into(), "finding".into());
    out.insert("rule_id".into(), rule_id.into());
    out.insert("fingerprint".into(), fingerprint.into());
    out.insert("reason".into(), reason.into());
    Value::Object(out)
}

fn certainty(certain: bool) -> Certainty {
    if certain {
        Certainty::Certain
    } else {
        Certainty::Uncertain
    }
}

/// `keys` as the established list when `certain`, else as the candidates
/// beside a `null` list.
fn established(certain: bool, keys: Vec<String>) -> (Option<Vec<String>>, Option<Vec<String>>) {
    if certain {
        (Some(keys), None)
    } else {
        (None, Some(keys))
    }
}

fn baseline_gaps(
    pass: ComparisonPass,
    gaps: &[CoverageGap],
) -> impl Iterator<Item = BaselineGap> + '_ {
    gaps.iter().map(move |gap| BaselineGap {
        pass,
        code: gap.code.clone(),
        message: gap.message.clone(),
    })
}

/// Where `finding` goes in a report: see [`CheckReport::new`].
fn order(finding: &Finding) -> (String, u8, String, String, String, String) {
    let severity = match finding.severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
    };
    (
        finding.sheet.clone(),
        severity,
        finding.rule.clone(),
        finding.message.clone(),
        finding.key.clone(),
        finding.evidence.to_string(),
    )
}

/// Give every repeat of a key its occurrence number.
fn unique_keys<'a>(findings: impl Iterator<Item = &'a mut Finding>) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for finding in findings {
        let count = seen.entry(finding.key.clone()).or_default();
        *count += 1;
        if *count > 1 {
            finding.key = format!("{}#{count}", finding.key);
        }
    }
}

#[cfg(test)]
mod baseline_tests;
#[cfg(test)]
mod tests;
