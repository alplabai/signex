//! The run over the list: each entry checked once, in list order, into
//! findings, waived findings, the `passed` rules and one verdict (#3066).

use std::collections::HashSet;

use serde_json::{Map, Value, json};
use signex_types::check::{
    BOM_RUN, CheckReport, DRC_RUN, ERC_RUN, Finding, RequirementNote, RequirementReads,
    RequirementVerdict, Severity, VerdictStatus, WaivedFinding,
};
use signex_types::project::{Requirement, RequirementEntry, WAIVER_KEY};

use crate::{
    Facts, Miss, Needs, REQUIREMENTS_CHECK, entry_label, entry_rule, evaluate, finding, rule_set,
    run_cautions, run_only, run_warnings,
};

/// What the run has found so far.
#[derive(Default)]
struct Run {
    findings: Vec<Finding>,
    waived: Vec<WaivedFinding>,
    passed: Vec<String>,
    verdicts: Vec<RequirementVerdict>,
    /// Turned-off entries and waivers that waive nothing, for `warnings`,
    /// each with its requirement's id.
    notes: Vec<RequirementNote>,
    /// What each evaluated requirement reads (#3937).
    reads: Vec<RequirementReads>,
}

/// The entry being checked.
struct Entry<'a> {
    index: usize,
    entry: &'a RequirementEntry,
    label: String,
    rule: String,
    id: Option<&'a str>,
}

impl Entry<'_> {
    fn verdict(&self, status: VerdictStatus) -> RequirementVerdict {
        RequirementVerdict {
            rule: self.rule.clone(),
            index: self.index,
            id: self.id.map(str::to_string),
            kind: self
                .entry
                .requirement()
                .map(|requirement| requirement.kind.name().to_string())
                .or_else(|| {
                    let kind = self.entry.raw().get("kind");
                    kind.and_then(Value::as_str).map(str::to_string)
                }),
            status,
            reason: None,
            waiver: None,
            evidence: Vec::new(),
        }
    }
}

/// See [`crate::check_report`].
pub(crate) fn check_report(facts: &Facts) -> CheckReport {
    let only = run_only(facts.only.as_deref());
    let mut run = Run::default();
    let mut seen: HashSet<&str> = HashSet::new();
    if facts.unreadable_list {
        let miss =
            Miss::new("The project's requirements are not a list, so none of them was checked");
        let finding = finding(facts, "req::requirements", Severity::Error, "", miss);
        run.findings.push(finding);
    }
    let mut named = false;
    for (index, entry) in facts.requirements.iter().enumerate() {
        // Readable or not, an entry's id is taken; a later entry with the
        // same id is not checked and its rule never counts as passed.
        let id = entry.id().map(str::trim).filter(|id| !id.is_empty());
        let repeated = id.is_some_and(|id| !seen.insert(id));
        if only.is_some() && id != only {
            continue;
        }
        named = true;
        let at = Entry {
            index,
            entry,
            label: entry_label(entry, index),
            rule: entry_rule(entry, index),
            id,
        };
        run.entry(facts, &at, repeated);
    }
    // A run of one id that no entry has checked nothing: not a pass.
    if let Some(only) = only
        && !named
        && !facts.unreadable_list
    {
        let message = format!("No requirement has the id {only}, so none was checked");
        let miss = Miss::new(message).with("only", json!(only));
        let finding = finding(facts, "req::requirements", Severity::Error, "only", miss);
        run.findings.push(finding);
    }
    let mut warnings = facts.warnings.clone();
    // This crate's own notes and the BOM's are the requirements' alone
    // (#3937): the checklist's ERC and DRC links leave them out.
    let mut notes: Vec<RequirementNote> = facts
        .bom_warnings
        .iter()
        .map(|warning| RequirementNote::bom(warning.as_str()))
        .collect();
    if facts.requirements.is_empty() && !facts.unreadable_list && only.is_none() {
        notes.push(RequirementNote::own(
            "The project lists no requirements",
            None,
        ));
    }
    notes.extend(run.notes);
    warnings.extend(notes.iter().map(|note| note.text.clone()));
    warnings.extend(run_warnings(ERC_RUN, facts.erc.as_ref()));
    warnings.extend(run_warnings(DRC_RUN, facts.drc.as_ref()));
    // A DRC caution stays a caution here, so it does not make this run
    // incomplete (#3919).
    let mut cautions = run_cautions(ERC_RUN, facts.erc.as_ref());
    cautions.extend(run_cautions(DRC_RUN, facts.drc.as_ref()));
    CheckReport::new(
        REQUIREMENTS_CHECK,
        run.findings,
        run.waived,
        Vec::new(),
        warnings,
    )
    .with_cautions(cautions)
    .with_requirement_notes(notes)
    .with_requirement_reads(run.reads)
    .with_made_runs(made_runs(facts))
    .with_passed(run.passed)
    .with_verdicts(run.verdicts)
    .with_rule_set(rule_set(facts))
}

/// The runs of other checks `facts` hold, finished or not, by the names
/// their warnings carry, and the BOM when the app built it.
fn made_runs(facts: &Facts) -> Vec<String> {
    [
        (ERC_RUN, facts.erc.is_some()),
        (DRC_RUN, facts.drc.is_some()),
        (BOM_RUN, facts.parts.is_some() || facts.bom.is_some()),
    ]
    .into_iter()
    .filter(|(_, made)| *made)
    .map(|(run, _)| run.to_string())
    .collect()
}

impl Run {
    fn entry(&mut self, facts: &Facts, at: &Entry, repeated: bool) {
        let severity = at
            .entry
            .requirement()
            .map_or(Severity::Error, |requirement| requirement.severity);
        if repeated {
            let id = at.id.unwrap_or_default();
            let message = format!(
                "Requirement {id} uses an id an earlier requirement has, so it was not checked"
            );
            let miss = Miss::new(message.clone()).with("index", json!(at.index));
            let subject = format!("duplicate {}", at.index);
            self.passed.retain(|done| done != &at.rule);
            self.not_checked(facts, at, severity, &subject, miss, message);
            return;
        }
        let requirement = match at.entry {
            RequirementEntry::Unreadable { reason, .. } => {
                let message = format!(
                    "Requirement {} could not be read ({reason}), so it was not checked",
                    at.label
                );
                let miss = Miss::new(message.clone())
                    .with("reason", json!(reason))
                    .with("index", json!(at.index));
                let subject = format!("unreadable {}", at.index);
                self.not_checked(facts, at, Severity::Error, &subject, miss, message);
                return;
            }
            RequirementEntry::Known { requirement, .. } => requirement,
        };
        if at.id.is_none() {
            let message = format!("Requirement {} has no id, so it was not checked", at.label);
            let miss = Miss::new(message.clone());
            self.not_checked(facts, at, severity, "no id", miss, message);
            return;
        }
        if !requirement.enabled {
            let message = format!(
                "Requirement {} is turned off, so it was not checked",
                at.label
            );
            let mut verdict = at.verdict(VerdictStatus::NotChecked);
            verdict.reason = Some(message.clone());
            self.verdicts.push(verdict);
            self.notes.push(RequirementNote::own(message, at.id));
            return;
        }
        if let Some(id) = at.id {
            self.reads.push(RequirementReads {
                id: id.to_string(),
                runs: Needs::of_kind(&requirement.kind).runs(),
            });
        }
        self.evaluated(facts, at, requirement);
    }

    /// An entry that is not evaluated: its finding and its verdict.
    fn not_checked(
        &mut self,
        facts: &Facts,
        at: &Entry,
        severity: Severity,
        subject: &str,
        miss: Miss,
        reason: String,
    ) {
        let finding = finding(facts, &at.rule, severity, subject, miss);
        let mut verdict = at.verdict(VerdictStatus::NotChecked);
        verdict.reason = Some(reason);
        verdict.evidence.push(evidence_of(&finding));
        self.verdicts.push(verdict);
        self.findings.push(finding);
    }

    /// An entry evaluated against the facts. A waiver with a reason moves
    /// the measured shortfalls to `waived`; what could not be evaluated
    /// stays a finding.
    fn evaluated(&mut self, facts: &Facts, at: &Entry, requirement: &Requirement) {
        let misses = evaluate(requirement, facts);
        let measured = misses.iter().any(|miss| !miss.unchecked);
        let status = match (misses.is_empty(), measured) {
            (true, _) => VerdictStatus::Pass,
            (false, true) => VerdictStatus::Fail,
            (false, false) => VerdictStatus::NotChecked,
        };
        let waiver = requirement
            .waiver
            .as_ref()
            .filter(|waiver| waiver.applies());
        if requirement.waiver.is_some() && waiver.is_none() {
            let message = format!(
                "Requirement {}'s waiver gives no reason, so it waives nothing",
                at.label
            );
            self.notes.push(RequirementNote::own(message, at.id));
        }
        let waiver = waiver.map(|waiver| waiver_json(at, &waiver.reason));
        let mut verdict = at.verdict(status);
        for miss in misses {
            let unchecked = miss.unchecked;
            let miss = miss.with("kind", json!(requirement.kind.name()));
            let subject = miss.subject.clone();
            let finding = finding(facts, &at.rule, requirement.severity, &subject, miss);
            verdict.evidence.push(evidence_of(&finding));
            match &waiver {
                Some(waiver) if !unchecked => self.waived.push(WaivedFinding {
                    finding,
                    waiver: waiver.clone(),
                }),
                _ => self.findings.push(finding),
            }
        }
        if status == VerdictStatus::Pass {
            self.passed.push(at.rule.clone());
        }
        if status == VerdictStatus::Fail {
            verdict.waiver = waiver;
        }
        self.verdicts.push(verdict);
    }
}

/// A requirement's waiver as a report's waiver object: the stored waiver
/// with `kind` (`requirement`), `rule_id` and its trimmed `reason`.
fn waiver_json(at: &Entry, reason: &str) -> Value {
    let mut out = match at.entry.raw().get(WAIVER_KEY) {
        Some(Value::Object(stored)) => stored.clone(),
        _ => Map::new(),
    };
    out.insert("kind".into(), "requirement".into());
    out.insert("rule_id".into(), at.rule.clone().into());
    out.insert("reason".into(), reason.trim().into());
    Value::Object(out)
}

/// What a verdict says of one of its findings.
fn evidence_of(finding: &Finding) -> Value {
    json!({
        "message": finding.message,
        "sheet": finding.sheet,
        "evidence": finding.evidence,
    })
}
