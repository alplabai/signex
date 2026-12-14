//! What a checklist item links to and what that link says now: a check (the
//! project's ERC or DRC run, its title block, one of its requirements) or a
//! design object, which has no result of its own. The text form is the one a
//! command takes: `erc`, `drc`, `title_block`, `requirement:<id>`,
//! `object:<what>`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::check::{CheckReport, DRC_RUN, ERC_RUN, warning_run};
use crate::project::ProjectData;

/// The project parameters a filled title block has, each not blank.
pub const TITLE_BLOCK_REQUIRED: [&str; 4] = ["title", "document_number", "rev", "date"];

/// The requirement id the checklist's own ERC check runs under.
const ERC_RUN_ID: &str = "checklist::erc";
/// The requirement id the checklist's own DRC check runs under.
const DRC_RUN_ID: &str = "checklist::drc";

/// What an item links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChecklistLink {
    /// The project's ERC run: it passes with no error finding.
    Erc,
    /// The DRC run of the project's board: it passes with no error finding.
    Drc,
    /// The project parameters of [`TITLE_BLOCK_REQUIRED`] are all set.
    TitleBlock,
    /// One of the project's requirements, by id.
    Requirement { id: String },
    /// A part, pin, net, sheet or board object, as typed; no check.
    Object { target: String },
}

/// What a link says now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkResult {
    /// The check passes.
    Passes,
    /// The check fails with this many findings.
    Fails(usize),
    /// The check found nothing, but the run did not cover the whole design
    /// (a sheet it could not read): [`ChecklistLink::gap`] says why.
    Incomplete,
    /// The check has not run, or the run did not check it.
    NotRun,
    /// The link is to a design object: there is nothing to run.
    NoCheck,
}

impl LinkResult {
    /// The result's name in a command's answer.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Passes => "passes",
            Self::Fails(_) => "fails",
            Self::Incomplete => "incomplete",
            Self::NotRun => "not_run",
            Self::NoCheck => "no_check",
        }
    }
}

impl ChecklistLink {
    /// The link `text` names; `None` for an empty text, which clears it.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let link = match text.split_once(':') {
            None => match text {
                "erc" => Self::Erc,
                "drc" => Self::Drc,
                "title_block" => Self::TitleBlock,
                _ => return Err(text.to_string()),
            },
            Some((kind, rest)) => {
                let rest = rest.trim();
                match kind.trim() {
                    "requirement" if !rest.is_empty() => Self::Requirement { id: rest.into() },
                    "object" if !rest.is_empty() => Self::Object {
                        target: rest.into(),
                    },
                    _ => return Err(text.to_string()),
                }
            }
        };
        Ok(Some(link))
    }

    /// The text [`Self::parse`] reads back as this link.
    pub fn to_text(&self) -> String {
        match self {
            Self::Erc => "erc".into(),
            Self::Drc => "drc".into(),
            Self::TitleBlock => "title_block".into(),
            Self::Requirement { id } => format!("requirement:{id}"),
            Self::Object { target } => format!("object:{target}"),
        }
    }

    /// The requirement id a run checks this link under: the project's own
    /// for a requirement, the checklist's own for ERC and DRC; `None` for a
    /// link that runs nothing.
    pub fn run_id(&self) -> Option<&str> {
        match self {
            Self::Erc => Some(ERC_RUN_ID),
            Self::Drc => Some(DRC_RUN_ID),
            Self::Requirement { id } => Some(id),
            Self::TitleBlock | Self::Object { .. } => None,
        }
    }

    /// The run whose warnings are this link's own: ERC's or DRC's.
    fn own_run(&self) -> Option<&'static str> {
        match self {
            Self::Erc => Some(ERC_RUN),
            Self::Drc => Some(DRC_RUN),
            _ => None,
        }
    }

    /// Is `warning` of `report` about this link (#3937)? A requirement link
    /// reads every warning, since the report does not say which runs a
    /// requirement depends on. The ERC and DRC links read their own run's,
    /// not the requirements' own notes, and every warning of no known
    /// source, so a gap nobody can place never passes silently.
    fn concerns(&self, report: &CheckReport, warning: &str) -> bool {
        if matches!(self, Self::Requirement { .. }) {
            return true;
        }
        match warning_run(warning) {
            Some(run) => self.own_run() == Some(run),
            None => !report.requirement_notes.iter().any(|note| note == warning),
        }
    }

    /// Why `report`'s run did not cover what this link checks: the
    /// warnings that say the run skipped a part and are about this link, in
    /// order, as written; none for a link that runs nothing.
    pub fn gaps<'r>(&self, report: &'r CheckReport) -> Vec<&'r str> {
        if self.run_id().is_none() {
            return Vec::new();
        }
        report
            .skipped_warnings()
            .into_iter()
            .filter(|warning| self.concerns(report, warning))
            .collect()
    }

    /// The first of [`Self::gaps`].
    pub fn gap<'r>(&self, report: &'r CheckReport) -> Option<&'r str> {
        self.gaps(report).into_iter().next()
    }

    /// How many of `report`'s cautions (warnings about the rules a run
    /// used, not a part it skipped) are about this link; 0 for a link that
    /// runs nothing.
    pub fn caution_count(&self, report: &CheckReport) -> usize {
        if self.run_id().is_none() {
            return 0;
        }
        report
            .cautions
            .iter()
            .filter(|caution| self.concerns(report, caution))
            .count()
    }

    /// What the link says over `data` and the last run's `report`. The title
    /// block is read from `data` at once; a link with a run id reads the
    /// rule the requirement checks file it under (`req::<id>`, as
    /// `signex_req::entry_rule` names an entry with that id): a finding
    /// fails it, then a [`Self::gap`] leaves it incomplete, then it passes.
    pub fn result(&self, data: &ProjectData, report: Option<&CheckReport>) -> LinkResult {
        if *self == Self::TitleBlock {
            let missing = title_block_missing(data).len();
            return if missing == 0 {
                LinkResult::Passes
            } else {
                LinkResult::Fails(missing)
            };
        }
        let Some(id) = self.run_id() else {
            return LinkResult::NoCheck;
        };
        let Some(report) = report else {
            return LinkResult::NotRun;
        };
        let rule = format!("req::{id}");
        let failed = report.findings.iter().filter(|f| f.rule == rule).count();
        if failed > 0 {
            LinkResult::Fails(failed)
        } else if !report.passed.contains(&rule) {
            LinkResult::NotRun
        } else if self.gap(report).is_some() {
            LinkResult::Incomplete
        } else {
            LinkResult::Passes
        }
    }
}

/// The report after a run of only the links whose run ids are `run_ids`
/// (one item's Run check): `ran`, plus what `previous` said of every other
/// link, so a check run alone does not forget the others' results. Of the
/// warnings (cautions and requirement notes too), `ran` replaces those of
/// every run it made ([`CheckReport::made_runs`]); the other runs' stay, and
/// so does one naming no run, which only a full run clears (#3937).
/// `incomplete` is worked out again.
pub fn merge_link_run(
    previous: Option<&CheckReport>,
    mut ran: CheckReport,
    run_ids: &[String],
) -> CheckReport {
    let Some(previous) = previous else {
        return ran;
    };
    let rules: Vec<String> = run_ids.iter().map(|id| format!("req::{id}")).collect();
    let kept = previous
        .findings
        .iter()
        .filter(|finding| !rules.contains(&finding.rule))
        .cloned();
    ran.findings.extend(kept);
    let passed = previous
        .passed
        .iter()
        .filter(|rule| !rules.contains(rule))
        .cloned();
    ran.passed.extend(passed);
    let kept = |warning: &String| {
        !ran.warnings.contains(warning)
            && warning_run(warning).is_none_or(|run| !ran.made_runs.iter().any(|made| made == run))
    };
    let warnings = kept_of(&previous.warnings, kept);
    let cautions = kept_of(&previous.cautions, kept);
    let notes = kept_of(&previous.requirement_notes, kept);
    ran.warnings.extend(warnings);
    ran.requirement_notes.extend(notes);
    let made = kept_of(&previous.made_runs, |run| !ran.made_runs.contains(run));
    ran.made_runs.extend(made);
    let mut all_cautions = std::mem::take(&mut ran.cautions);
    all_cautions.extend(cautions);
    ran.with_cautions(all_cautions)
}

/// The entries of `list` that `kept` keeps, in order.
fn kept_of(list: &[String], kept: impl Fn(&String) -> bool) -> Vec<String> {
    list.iter().filter(|entry| kept(entry)).cloned().collect()
}

/// Keys a newer build wrote inside an item's `link` (#3250): `encoded` is
/// the checklist an item edit is about to store, `stored` the value it
/// replaces. Each item whose link the edit left as it was gets its stored
/// link object back, with those keys; a changed or cleared link drops them.
pub(super) fn keep_stored_links(stored: &Value, encoded: &mut Value) {
    let Some(before) = stored.get("items").and_then(Value::as_array) else {
        return;
    };
    let Some(after) = encoded.get_mut("items").and_then(Value::as_array_mut) else {
        return;
    };
    let decode = |link: &Value| serde_json::from_value::<ChecklistLink>(link.clone()).ok();
    for item in after {
        let old_link = before
            .iter()
            .find(|old| old.get("id").is_some() && old.get("id") == item.get("id"))
            .and_then(|old| old.get("link"));
        let (Some(old_link), Some(new_link)) = (old_link, item.get_mut("link")) else {
            continue;
        };
        if decode(old_link).is_some_and(|old| Some(old) == decode(new_link)) {
            *new_link = old_link.clone();
        }
    }
}

/// The [`TITLE_BLOCK_REQUIRED`] parameters `data` leaves blank.
pub fn title_block_missing(data: &ProjectData) -> Vec<&'static str> {
    TITLE_BLOCK_REQUIRED
        .into_iter()
        .filter(|key| {
            data.parameters
                .get(*key)
                .is_none_or(|value| value.trim().is_empty())
        })
        .collect()
}
