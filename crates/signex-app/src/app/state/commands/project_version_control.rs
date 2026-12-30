//! What the core knows of a project's version control, from the last probe of
//! its folder and the commit queue, and the command that turns "Commit every
//! save" on or off. The Project tab's section shows the same facts. Shapes:
//! `docs/PROJECT_TAB.md`, "Commands".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::ProjectSectionCommand;

use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::project_fs::git_marker;
use crate::app::state::{DocumentState, LoadedProject, ProjectId};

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
    /// told that the folder is missing.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Absent | Self::FolderMissing => "absent",
            Self::Unknown => "unknown",
        }
    }

    /// Whether the last probe found no repository, whatever the reason.
    pub(crate) const fn is_known_absent(self) -> bool {
        matches!(self, Self::Absent | Self::FolderMissing)
    }
}

/// What the Version control section shows and its answer carries.
pub(crate) struct VersionControlFacts {
    pub(crate) repository: Repository,
    /// Commits of this project's saves queued or running.
    pub(crate) pending: usize,
}

/// The "Commit every save" choice of `project` and its repository.
pub(crate) fn version_control_block(docs: &DocumentState, project: &LoadedProject) -> Value {
    let facts = docs.version_control_facts(project);
    json!({
        "version_control": {
            "commit_on_save": project.data.enable_git,
            "repository": facts.repository.token(),
            "pending_commits": facts.pending,
        }
    })
}

impl DocumentState {
    /// The last probe of `project`'s folder and the commit queue.
    pub(crate) fn version_control_facts(&self, project: &LoadedProject) -> VersionControlFacts {
        // The folder the tree's Enable Version Control probes and inits.
        let folder = project.path.parent().unwrap_or(Path::new(""));
        let dir = Path::new(&project.data.dir);
        let facts = &self.project_fs.facts;
        let repository = if facts.is_missing(folder) {
            Repository::FolderMissing
        } else if facts.lacks_git(folder) {
            Repository::Absent
        } else if facts.knows_present(&git_marker(folder)) {
            Repository::Present
        } else {
            Repository::Unknown
        };
        VersionControlFacts {
            repository,
            pending: self.version_queue.files_committing(|root| root == dir),
        }
    }

    /// Why "Commit every save" may not be turned `on` for `project` now.
    pub(crate) fn version_control_refusal(&self, project: ProjectId, on: bool) -> Option<String> {
        let project = self.project_by_id(project)?;
        let lacks = (self.version_control_facts(project).repository).is_known_absent();
        (on && lacks && !project.data.enable_git).then(|| {
            "the project folder has no Git repository: run Enable Version Control first".to_string()
        })
    }

    /// `project_set_version_control document= on=`. A held project is named
    /// before a missing repository.
    pub(super) fn plan_project_set_version_control(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(&OperandValue::Bool(on)) = operands.get("on") else {
            return Err("needs the operand `on`".to_string().into());
        };
        let project = self.project_of_call(call, operands)?.id;
        if let Some(reason) = self.version_control_refusal(project, on) {
            return Err(PlanRefusal::OnProject {
                project,
                reason: Box::new(reason.into()),
            });
        }
        let command = ProjectSectionCommand::SetVersionControl { on };
        self.plan_section(call, operands, command, version_control_block)
    }
}
