//! Run checks (mockup row 206): the checks the items link to, run through
//! the requirement checks off the UI thread over the project as it is in
//! memory; that run reads closed sheets and a closed board from disk. Which
//! checks they are, and the results, are the core's
//! (`state/checklist_runs.rs`). Nothing is written and nothing reaches
//! Messages.

use std::sync::Arc;

use chrono::Utc;
use iced::Task;

use super::{ChecklistMsg, ChecklistRun, message};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Run checks (`only`: the link card's Run check of that item), for the
    /// tab and the command; the tab shows the result when it lands. A run
    /// already going keeps going and this one is not started.
    pub(crate) fn run_checklist_in_tab(
        &mut self,
        project_id: ProjectId,
        only: Option<String>,
    ) -> Task<Message> {
        run_checklist_in_tab(self, project_id, only)
    }
}

fn run_checklist_in_tab(
    app: &mut Signex,
    project_id: ProjectId,
    only: Option<String>,
) -> Task<Message> {
    let started = (app.document_state).start_checklist_run(project_id, only.as_deref());
    let Some(checks) = started else {
        return Task::none();
    };
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let job = app.requirements_job_over(project, checks.entries, false, None);
    let only = checks.only;
    Task::perform(
        async move {
            let ran = crate::io_ports::worker::run_job(job)
                .await
                .map_err(|error| format!("the check did not finish: {error}"));
            ChecklistRun {
                report: ran.map(|(report, _)| report),
                finished_at: Utc::now(),
            }
        },
        move |run| {
            let msg = ChecklistMsg::RunFinished {
                run: Arc::new(run),
                only,
            };
            message(project_id, msg)
        },
    )
}
