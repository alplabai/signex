//! The last run of each open project's checklist checks, and whether one is
//! under way (#1291). Not project data: it is never saved, and it goes when
//! its project closes.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use signex_types::check::CheckReport;
use signex_types::project::merge_link_run;

use crate::app::core::project_id::ProjectId;

/// One run of the linked checks: what it found and when it finished.
#[derive(Debug, Clone)]
pub struct ChecklistRun {
    pub report: Result<CheckReport, String>,
    pub finished_at: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct ChecklistRuns(HashMap<ProjectId, ProjectRuns>);

#[derive(Debug, Default)]
struct ProjectRuns {
    is_running: bool,
    last: Option<Arc<ChecklistRun>>,
}

impl ChecklistRuns {
    pub(crate) fn is_running(&self, project: ProjectId) -> bool {
        self.0.get(&project).is_some_and(|runs| runs.is_running)
    }

    /// The last run that ended, also when it did not finish its checks.
    pub(crate) fn last(&self, project: ProjectId) -> Option<&ChecklistRun> {
        self.0.get(&project)?.last.as_deref()
    }

    /// The report of the last run, when that run finished its checks.
    pub(crate) fn report(&self, project: ProjectId) -> Option<&CheckReport> {
        self.last(project)?.report.as_ref().ok()
    }

    /// A run starts. Whether it may: one that is under way keeps going.
    pub(crate) fn start(&mut self, project: ProjectId) -> bool {
        let runs = self.0.entry(project).or_default();
        !std::mem::replace(&mut runs.is_running, true)
    }

    /// `run` ended and is the last one. One that checked only the run ids
    /// `only` keeps what the run before it said of the others.
    pub(crate) fn finish(
        &mut self,
        project: ProjectId,
        run: Arc<ChecklistRun>,
        only: Option<&[String]>,
    ) {
        let merged = match (only, run.report.as_ref()) {
            (Some(ids), Ok(report)) => Some(ChecklistRun {
                report: Ok(merge_link_run(self.report(project), report.clone(), ids)),
                finished_at: run.finished_at,
            }),
            _ => None,
        };
        self.0.insert(
            project,
            ProjectRuns {
                is_running: false,
                last: Some(merged.map(Arc::new).unwrap_or(run)),
            },
        );
    }

    pub(crate) fn forget(&mut self, project: ProjectId) {
        self.0.remove(&project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> Arc<ChecklistRun> {
        let report = CheckReport::new(
            "requirements",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        Arc::new(ChecklistRun {
            report: Ok(report),
            finished_at: DateTime::UNIX_EPOCH,
        })
    }

    #[test]
    fn a_project_has_one_run_at_a_time_and_keeps_its_own_results() {
        let (one, other) = (ProjectId::test_id(1), ProjectId::test_id(2));
        let mut runs = ChecklistRuns::default();
        assert!(runs.start(one));
        assert!(!runs.start(one), "one is under way");
        assert!(runs.start(other));

        runs.finish(one, run(), None);
        assert!(!runs.is_running(one));
        assert!(runs.is_running(other));
        assert!(runs.report(one).is_some());
        assert!(runs.last(other).is_none());
        assert!(runs.start(one), "the last one ended");
        assert!(runs.report(one).is_some(), "until the next one ends");
    }

    #[test]
    fn a_closed_project_leaves_nothing() {
        let project = ProjectId::test_id(1);
        let mut runs = ChecklistRuns::default();
        runs.finish(project, run(), None);
        assert!(runs.start(project));
        runs.forget(project);
        assert!(runs.last(project).is_none());
        assert!(!runs.is_running(project));
    }
}
