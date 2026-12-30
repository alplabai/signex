//! Version control section of the Project tab (#1693): whether the project
//! folder has a Git repository (from the last filesystem probe), Enable
//! Version Control… (the project tree's dialog: `git init`, the first
//! commit), and the "Commit every save" switch, which is the `.snxprj`
//! `enable_git` flag and a General step. Turning it off keeps the repository.
//! The look (mockup row 35) is in `view`; the branch, last commit and author
//! it shows are the `project_git` slice's, which the History panel shares.

mod view;

#[cfg(test)]
mod tests;

use crate::app::Signex;
use crate::app::state::ProjectId;

pub(super) use crate::app::state::commands::project_version_control::{
    Repository, VersionControlFacts,
};
pub(super) use view::{GitView, view};

/// Whether the Commit every save switch may be flipped from `on`: turning it
/// on needs a repository; turning it off never does.
pub(crate) fn may_toggle_commit_on_save(on: bool, repository: Repository) -> bool {
    on || !repository.is_known_absent()
}

impl Signex {
    /// The Commit every save check: one General step.
    pub(super) fn toggle_project_version_control(&mut self, project_id: ProjectId, on: bool) {
        toggle_project_version_control(self, project_id, on)
    }

    /// Enable Version Control…: the project tree's dialog for this project.
    pub(super) fn open_version_control_from_tab(
        &mut self,
        project_id: ProjectId,
    ) -> iced::Task<crate::app::Message> {
        open_version_control_from_tab(self, project_id)
    }
}

fn toggle_project_version_control(app: &mut Signex, project_id: ProjectId, on: bool) {
    if let Some(reason) = app.document_state.version_control_refusal(project_id, on) {
        crate::diagnostics::log_warning(format!("Project tab: {reason}"));
        return;
    }
    let command = signex_engine::ProjectSectionCommand::SetVersionControl { on };
    if let Err(problem) = app.apply_project_section(project_id, &command) {
        crate::diagnostics::log_warning(format!("Project tab: {problem}"));
    }
}

fn open_version_control_from_tab(
    app: &mut Signex,
    project_id: ProjectId,
) -> iced::Task<crate::app::Message> {
    match app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == project_id)
    {
        Some(idx) => app.open_enable_version_control_dialog(vec![idx]),
        None => {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; nothing to put under version control",
            );
            iced::Task::none()
        }
    }
}
