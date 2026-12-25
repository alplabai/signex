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

use std::path::Path;

use crate::app::Signex;
use crate::app::state::project_fs::git_marker;
use crate::app::state::{LoadedProject, ProjectId};

pub(super) use view::{GitView, view};

/// Whether the project folder holds a Git repository, as last probed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repository {
    Present,
    Absent,
    /// The project folder itself is not there, as after a drive was
    /// unplugged: whether it holds a repository is not known.
    FolderMissing,
    /// Not probed yet.
    Unknown,
}

impl Repository {
    /// The token of the `project_settings` answer. A command client is not
    /// told that the folder is missing (Hakan 2026-12-25).
    pub(crate) const fn token(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Absent | Self::FolderMissing => "absent",
            Self::Unknown => "unknown",
        }
    }

    /// Whether the last probe found no repository, whatever the reason.
    const fn is_known_absent(self) -> bool {
        matches!(self, Self::Absent | Self::FolderMissing)
    }
}

/// What the section shows, read from the Model.
pub(crate) struct VersionControlFacts {
    pub repository: Repository,
    /// Commits of this project's saves queued or running.
    pub pending: usize,
}

/// Whether the Commit every save switch may be flipped from `on`: turning it
/// on needs a repository; turning it off never does.
pub(crate) fn may_toggle_commit_on_save(on: bool, repository: Repository) -> bool {
    on || !repository.is_known_absent()
}

impl Signex {
    /// The section's facts for `project`, read from the Model: the last
    /// probe of its folder and the commit queue.
    pub(crate) fn version_control_facts(&self, project: &LoadedProject) -> VersionControlFacts {
        version_control_facts(self, project)
    }

    /// Why "Commit every save" may not be turned on for `project_id` now.
    pub(crate) fn version_control_refusal(
        &self,
        project_id: ProjectId,
        on: bool,
    ) -> Option<String> {
        version_control_refusal(self, project_id, on)
    }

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

fn version_control_facts(app: &Signex, project: &LoadedProject) -> VersionControlFacts {
    // The folder the tree's Enable Version Control probes and inits.
    let folder = project.path.parent().unwrap_or(Path::new(""));
    let dir = Path::new(&project.data.dir);
    let facts = &app.document_state.project_fs.facts;
    let repository = if facts.is_missing(folder) {
        Repository::FolderMissing
    } else if facts.lacks_git(folder) {
        Repository::Absent
    } else if facts.knows_present(&git_marker(folder)) {
        Repository::Present
    } else {
        Repository::Unknown
    };
    let pending = (app.document_state.version_queue).files_committing(|root| root == dir);
    VersionControlFacts {
        repository,
        pending,
    }
}

fn version_control_refusal(app: &Signex, project_id: ProjectId, on: bool) -> Option<String> {
    let project = app.document_state.project_by_id(project_id)?;
    let lacks = (app.version_control_facts(project).repository).is_known_absent();
    (on && lacks && !project.data.enable_git).then(|| {
        "the project folder has no Git repository: run Enable Version Control first".to_string()
    })
}

fn toggle_project_version_control(app: &mut Signex, project_id: ProjectId, on: bool) {
    if let Some(reason) = app.version_control_refusal(project_id, on) {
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
