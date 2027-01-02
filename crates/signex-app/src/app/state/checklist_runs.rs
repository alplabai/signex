//! Which checks a run of the design checklist makes (mockup row 206), and the
//! writes to the runs kept in the core (`DocumentState::checklist_runs`,
//! `app/core/checks/checklist_runs.rs`). The shell makes the run and hands
//! over when it ended. Reads go through the field.

use std::sync::Arc;

use serde_json::json;
use signex_types::project::{ChecklistLink, ProjectData, RequirementEntry};

use super::{DocumentState, ProjectId};
use crate::app::core::checks::checklist_runs::ChecklistRun;

/// What a run that started checks.
#[derive(Debug)]
pub(crate) struct ChecklistChecks {
    pub(crate) entries: Vec<RequirementEntry>,
    /// The run ids of a one-item run, for [`DocumentState::finish_checklist_run`].
    pub(crate) only: Option<Vec<String>>,
}

impl DocumentState {
    /// Start a run of the checks the items of `project`'s checklist link to,
    /// or only of item `item`'s. `None` when one is under way, which keeps
    /// going, or when the project is not open.
    pub(crate) fn start_checklist_run(
        &mut self,
        project: ProjectId,
        item: Option<&str>,
    ) -> Option<ChecklistChecks> {
        let data = &self.project_by_id(project)?.data;
        let checks = ChecklistChecks {
            entries: run_entries(data, item),
            only: item.map(|item| item_run_ids(data, item)),
        };
        self.checklist_runs.start(project).then_some(checks)
    }

    /// A run ended; `only` is what [`Self::start_checklist_run`] gave for it.
    /// One whose project closed meanwhile is dropped.
    pub(crate) fn finish_checklist_run(
        &mut self,
        project: ProjectId,
        run: Arc<ChecklistRun>,
        only: Option<&[String]>,
    ) {
        if self.project_by_id(project).is_none() {
            return;
        }
        self.checklist_runs.finish(project, run, only);
    }

    /// The project closed: its results go with it.
    pub(crate) fn forget_checklist_runs(&mut self, project: ProjectId) {
        self.checklist_runs.forget(project);
    }
}

/// The links of `data`'s checklist a run checks: every item's, or only item
/// `only`'s.
fn run_links(data: &ProjectData, only: Option<&str>) -> Vec<ChecklistLink> {
    let Ok(Some(checklist)) = data.design_checklist() else {
        return Vec::new();
    };
    checklist
        .items
        .into_iter()
        .filter(|item| only.is_none_or(|id| item.id == id))
        .filter_map(|item| item.link)
        .collect()
}

/// The requirement entries a run checks for `data`'s checklist (or item
/// `only` of it): the project's requirements an item links to, and the
/// checklist's own ERC and DRC checks when an item links to them (errors
/// fail them, warnings do not).
fn run_entries(data: &ProjectData, only: Option<&str>) -> Vec<RequirementEntry> {
    let links = run_links(data, only);
    let mut entries: Vec<RequirementEntry> = data
        .requirements
        .iter()
        .filter(|entry| {
            links.iter().any(|link| {
                matches!(link, ChecklistLink::Requirement { id } if entry.id() == Some(id.as_str()))
            })
        })
        .cloned()
        .collect();
    for (link, kind) in [
        (ChecklistLink::Erc, "erc_clean"),
        (ChecklistLink::Drc, "drc_clean"),
    ] {
        if links.contains(&link)
            && let Some(id) = link.run_id()
        {
            entries.push(RequirementEntry::read(
                json!({"id": id, "kind": kind, "allow_warnings": true}),
            ));
        }
    }
    entries
}

/// The run ids item `item`'s link is checked under.
fn item_run_ids(data: &ProjectData, item: &str) -> Vec<String> {
    run_links(data, Some(item))
        .iter()
        .filter_map(|link| link.run_id().map(str::to_string))
        .collect()
}
