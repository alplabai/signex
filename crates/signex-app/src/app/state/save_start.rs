//! May a save start now (ADR-0006): the reasons that pass, asked in the order
//! each kind of save names them. The lasting ones are
//! [`crate::app::core::save_refusal::SaveRefusal`]; whether a save that may
//! start is written, waits or is refused is `save_plan.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

use super::scope::path_is_under;
use super::sheet_refs::file_label;
use super::{DocumentState, LoadedProject, MovedProjectDir, ProjectId};
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::path_ops::{PathOpConflict, PathOpId, leaf, refusal};

/// One question a save asks before it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    /// A rename or delete of the file, or of a folder above it.
    PathOp,
    /// As `PathOp`, and a project-wide read that holds the file.
    PathOpOrRead,
    /// A rename of its project's folder, running or done.
    FolderMoves,
    /// A delete in the folder of the project the file is.
    DeletePending,
    /// A branch switch of its repository.
    BranchSwitch,
    /// A History restore of it.
    Restore,
}

/// The order each kind of save asks in: with two reasons at once, the first
/// one is named.
pub(crate) mod save_order {
    use super::Check::{
        self, BranchSwitch, DeletePending, FolderMoves, PathOp, PathOpOrRead, Restore,
    };

    /// Ctrl+S on a tab and a save by path, before the kind's own order.
    pub(crate) const ASKED: &[Check] = &[PathOp, BranchSwitch, Restore];
    /// A sheet, a board and a library.
    pub(crate) const SHEET: &[Check] = &[PathOp, FolderMoves, BranchSwitch];
    pub(crate) const PROJECT: &[Check] = &[FolderMoves, PathOpOrRead, DeletePending, BranchSwitch];
    /// A block diagram and an Export Job.
    pub(crate) const DRAWING: &[Check] = &[BranchSwitch, PathOp, FolderMoves];
    /// A notebook and a report.
    pub(crate) const PAGE: &[Check] = &[FolderMoves, PathOp, BranchSwitch];
    /// A symbol and a footprint.
    pub(crate) const PRIMITIVE: &[Check] = &[PathOpOrRead, BranchSwitch, Restore, FolderMoves];
}

/// A save that asks to start.
pub(crate) struct SaveStart<'a> {
    pub(crate) path: &'a Path,
    pub(crate) order: &'static [Check],
    /// Of a save that waited: only operations registered before it count.
    pub(crate) queued_before: Option<PathOpId>,
    /// The folder a rename moved away from `path`, while it is gone from the
    /// disk; which folders to look at says [`DocumentState::is_left_by_rename`].
    pub(crate) moved_away: Option<&'a MovedProjectDir>,
}

/// Why a save may not start now; it passes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotNow {
    PathOp(PathOpConflict),
    FolderMoves(FolderMoves),
    DeletePending(DeletePending),
    BranchSwitch { root: PathBuf },
    Restoring,
}

/// What a rename of the project's folder does to a path in it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FolderMoves {
    Running,
    /// It moved to `to`; a write would make the old folder again.
    Done {
        to: PathBuf,
    },
}

/// A delete in a project's folder that still runs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DeletePending {
    deleting: PathBuf,
    project: String,
}

impl NotNow {
    /// The line that says the save of `path` did not start.
    pub(crate) fn save_line(&self, path: &Path) -> String {
        match self {
            Self::PathOp(conflict) => refusal(conflict, path, "saved"),
            Self::FolderMoves(moves) => moves.line(path, "save"),
            Self::DeletePending(pending) => pending.line("saved"),
            Self::BranchSwitch { root } => format!(
                "A branch switch of {} is still running, so {} was left alone",
                root.display(),
                path.display()
            ),
            Self::Restoring => format!(
                "A History restore of {} is still running, so the save was refused",
                file_label(path)
            ),
        }
    }
}

impl FolderMoves {
    /// The line for what was asked of `path`: `what` is "save", "open", ...
    pub(crate) fn line(&self, path: &Path, what: &str) -> String {
        match self {
            Self::Running => format!(
                "Cannot {what} {} while its project folder is being renamed. Try again once \
                 the rename has finished.",
                path.display()
            ),
            Self::Done { to } => format!(
                "Cannot {what} {}: its project folder was renamed to {}. Choose the location \
                 again.",
                path.display(),
                to.display()
            ),
        }
    }
}

impl DeletePending {
    /// `outcome` is what the project was not: "saved" or "closed".
    fn line(&self, outcome: &str) -> String {
        format!(
            "A delete of {} is still running, so the project {} was not {outcome}. \
             Try again once it finishes.",
            leaf(&self.deleting),
            self.project
        )
    }
}

impl DocumentState {
    /// Whether a save may start now, else the first reason of its order.
    pub(crate) fn may_save_start(&self, start: &SaveStart<'_>) -> Result<(), NotNow> {
        let why = (start.order.iter()).find_map(|check| self.not_now(*check, start));
        why.map_or(Ok(()), Err)
    }

    fn not_now(&self, check: Check, start: &SaveStart<'_>) -> Option<NotNow> {
        let path = start.path;
        let ops = &self.pending_path_ops;
        match check {
            Check::PathOp => match start.queued_before {
                Some(next) => ops.blocking_save_before(path, next),
                None => ops.blocking_save(path),
            }
            .map(NotNow::PathOp),
            Check::PathOpOrRead => ops.blocking_write(path).map(NotNow::PathOp),
            Check::FolderMoves => {
                (self.folder_moves(path, start.moved_away)).map(NotNow::FolderMoves)
            }
            Check::DeletePending => (self.projects.iter().find(|project| project.path == path))
                .and_then(|project| self.delete_pending_in(project))
                .map(NotNow::DeletePending),
            Check::BranchSwitch => (self.switching_root_of(path)).map(|root| {
                let root = root.to_path_buf();
                NotNow::BranchSwitch { root }
            }),
            Check::Restore => (self.pending_restores.contains(path)).then_some(NotNow::Restoring),
        }
    }

    /// What a rename of its project's folder does to `path`; `moved_away` as
    /// in [`SaveStart::moved_away`].
    pub(crate) fn folder_moves(
        &self,
        path: &Path,
        moved_away: Option<&MovedProjectDir>,
    ) -> Option<FolderMoves> {
        if self.is_in_moving_project(path) {
            return Some(FolderMoves::Running);
        }
        moved_away.map(|moved| FolderMoves::Done {
            to: moved.new.clone(),
        })
    }

    /// Whether `path` lies in a project whose folder is being renamed.
    pub(crate) fn is_in_moving_project(&self, path: &Path) -> bool {
        !self.project_folder_renames.is_empty()
            && self.projects.iter().any(|p| {
                self.project_folder_renames.contains(&p.id)
                    && path_is_under(path, p.dir(), p.case_fold)
            })
    }

    /// Whether `path` lies in the old folder of the rename `moved`, and no
    /// open project lives there again. If that folder also is still gone, a
    /// write would make it again.
    pub(crate) fn is_left_by_rename(&self, moved: &MovedProjectDir, path: &Path) -> bool {
        let is_old = |at: &Path| path_is_under(at, &moved.old, moved.fold);
        is_old(path) && !self.projects.iter().any(|project| is_old(project.dir()))
    }

    fn delete_pending_in(&self, project: &LoadedProject) -> Option<DeletePending> {
        let deleting = self.pending_path_ops.delete_under(project.dir())?;
        let project = project.data.name.clone();
        Some(DeletePending { deleting, project })
    }

    /// The repository a running branch switch checks out, if it holds `path`.
    /// Compared under the identity rule, so another spelling of its folder
    /// counts too.
    fn switching_root_of(&self, path: &Path) -> Option<&Path> {
        let root = self.branch_switch.as_deref()?;
        let under = || {
            let key = self.document_path_key(path);
            Path::new(&key).starts_with(Path::new(&self.document_path_key(root)))
        };
        (path.starts_with(root) || under()).then_some(root)
    }

    fn refuse_start(&self, path: &Path, order: &'static [Check]) -> Result<()> {
        let start = SaveStart {
            path,
            order,
            queued_before: None,
            moved_away: None,
        };
        (self.may_save_start(&start)).map_err(|why| anyhow!(why.save_line(path)))
    }

    /// Refuse a write of `path` while the branch switch of a repository that
    /// holds it runs: it would race the checkout.
    pub(crate) fn refuse_during_branch_switch(&self, path: &Path) -> Result<()> {
        self.refuse_start(path, &[Check::BranchSwitch])
    }

    /// Refuse a save of `path` while a branch switch of its folder or a
    /// History restore of it runs.
    pub(crate) fn refuse_save_while_restoring(&self, path: &Path) -> Result<()> {
        self.refuse_start(path, &[Check::BranchSwitch, Check::Restore])
    }

    /// Refuse to write `path` (`outcome` is "saved", "restored", ...) while a
    /// rename or delete of it, or of a directory above it, is in flight.
    pub(crate) fn refuse_while_path_op(&self, path: &Path, outcome: &str) -> Result<()> {
        match self.pending_path_ops.blocking_write(path) {
            Some(conflict) => Err(anyhow!(refusal(&conflict, path, outcome))),
            None => Ok(()),
        }
    }

    /// Why the project at `project_id` cannot be saved or closed now, when a
    /// delete under its folder is pending: its entry is pruned when the delete
    /// finishes, and the project file would meanwhile still list the file.
    pub(crate) fn refuse_project_while_delete_pending(
        &self,
        project_id: ProjectId,
        outcome: &str,
    ) -> Result<()> {
        let project = self.projects.iter().find(|p| p.id == project_id);
        match project.and_then(|project| self.delete_pending_in(project)) {
            Some(pending) => Err(anyhow!(pending.line(outcome))),
            None => Ok(()),
        }
    }

    /// The open diagram at `path`, when nothing keeps it from being saved.
    /// Asked after its [`save_order::DRAWING`]; its restore comes last.
    pub(crate) fn savable_diagram(&self, path: &Path) -> Result<&BlockDiagramEditor, Refusal> {
        let file = file_label(path);
        let Some(editor) = self.block_diagrams.editors.get(path) else {
            return Err(Refusal::NotOpen { file });
        };
        if editor.save_refusal().is_some() {
            let token = editor.token.clone();
            return Err(Refusal::ReadOnly { file, token });
        }
        if self.block_diagrams.saving.contains(path) {
            return Err(Refusal::Saving { file });
        }
        // The restore's rewrite and re-read would race this write.
        if self.pending_restores.contains(path) {
            return Err(Refusal::Restoring { file });
        }
        Ok(editor)
    }
}

#[cfg(test)]
#[path = "save_start_tests.rs"]
mod tests;
