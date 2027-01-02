//! The save of a project's file (ADR-0006) as two core operations of
//! [`DocumentState`]: what it does next, as `sheet_save.rs` is for a sheet,
//! and what its worker's report leaves. The app side is
//! `handlers/document_files/project_save.rs`.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow};
use signex_commands::admission::Subject;

use super::save_plan::{AdmittedSave, DiskCheck, SaveExpect};
use super::save_start::{SaveStart, save_order};
use super::save_step::{SaveStep, StoreAnswers};
use super::{CommitBytes, DocumentState, MovedProjectDir, ProjectId, ProjectWriteEnd};
use crate::app::core::recovery_filing::Refile;
use crate::library::NewLibraryDefaults;
use crate::library::commands::PendingLibrarySpec;
use crate::persist::{
    ContentHash, DiskDrift, LibraryCreated, ProjectSaveDone, ProjectWritePlan, SaveOutcome,
    SeenVersion,
};

/// One save of a project's file as it was asked.
pub(crate) struct ProjectSaveRequest {
    pub(crate) project_id: ProjectId,
    pub(crate) check: DiskCheck,
    pub(crate) asked_by: Subject,
}

/// What a project's save needs from outside the core.
pub(crate) struct ProjectSaveAnswers<'a> {
    pub(crate) store: StoreAnswers<'a>,
    /// The folder a rename moved away from the file ([`SaveStart::moved_away`]).
    pub(crate) left: Option<MovedProjectDir>,
    /// What a library the save creates starts with.
    pub(crate) defaults: &'a NewLibraryDefaults,
}

/// The write of a project's file and of the libraries it creates.
pub(crate) struct ProjectSaveWrite {
    pub(crate) save: AdmittedSave,
    pub(crate) plan: ProjectWritePlan,
    pub(crate) expect: SaveExpect,
    /// What the file held when the project was loaded or last saved.
    pub(crate) recorded: Option<ContentHash>,
}

/// Why a project's save ends before it creates a library.
pub(crate) struct EndedFirst {
    pub(crate) result: Result<SaveOutcome, String>,
    pub(crate) seen: Option<SeenVersion>,
}

/// What `look` at the project's file ends the save of `plan` with, if
/// anything: no library is created for a project whose own write would be
/// refused. Only a save that creates one looks; the write compares again.
pub(crate) fn ended_before_libraries(
    plan: &ProjectWritePlan,
    look: impl FnOnce() -> Result<Option<(DiskDrift, SeenVersion)>, String>,
) -> Option<EndedFirst> {
    if plan.pending.is_empty() {
        return None;
    }
    let (result, seen) = match look() {
        Ok(None) => return None,
        Ok(Some((drift, seen))) => (Ok(SaveOutcome::DiskChanged(drift)), Some(seen)),
        Err(why) => (Err(why), None),
    };
    Some(EndedFirst { result, seen })
}

/// What a project's save left, to be said in the order of its fields.
pub(crate) struct ProjectLanding {
    pub(crate) project_id: ProjectId,
    pub(crate) path: PathBuf,
    pub(crate) libraries: Vec<LibraryLanding>,
    pub(crate) saved: CommitBytes,
    pub(crate) end: ProjectEnd,
    /// Why the project was written without a library it lists, which the
    /// save records hold now.
    pub(crate) unmade: Option<String>,
}

/// One library the worker tried to create.
pub(crate) struct LibraryLanding {
    pub(crate) library_id: uuid::Uuid,
    pub(crate) spec: PendingLibrarySpec,
    pub(crate) lfs_rules_skipped: bool,
    pub(crate) end: LibraryEnd,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LibraryEnd {
    /// Not created, for this reason: the next save tries again.
    StaysPending(String),
    /// The project lists it now.
    Listed,
    /// It is on disk, and its project is gone or no longer asks for it.
    NotAskedFor,
}

/// How the write ended and what it left of the project.
pub(crate) enum ProjectEnd {
    Written {
        left: ProjectLeft,
        /// The recovery copies a new project id owes a move.
        refiles: Vec<Refile>,
    },
    NotWritten(ProjectWriteEnd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectLeft {
    /// The file holds the project as it is now.
    Clean,
    /// It changed while it was being written and stays unsaved.
    Unsaved,
    /// The save did not clean it, and it is not marked unsaved: closed
    /// meanwhile, say.
    Neither,
}

impl DocumentState {
    /// The file of the loaded project `project_id`.
    pub(crate) fn loaded_project_file(&self, project_id: ProjectId) -> Result<&Path> {
        (self.project_by_id(project_id))
            .map(|project| project.path.as_path())
            .with_context(|| format!("project {project_id:?} is no longer loaded"))
    }

    /// The loaded project whose file is at `path`.
    pub(crate) fn loaded_project_at(&self, path: &Path) -> Result<ProjectId> {
        (self.projects.iter())
            .find(|project| project.path == path)
            .map(|project| project.id)
            .with_context(|| format!("no loaded project at {}", path.display()))
    }

    /// The next step of the project save `request`. In this order: whether
    /// there is anything to write; what refuses a start; the store; the
    /// plan of the write, which ends the Project tab's typing run. Nothing is
    /// written here and no token is taken.
    pub(crate) fn plan_project_save(
        &mut self,
        request: ProjectSaveRequest,
        answers: ProjectSaveAnswers<'_>,
    ) -> Result<SaveStep<ProjectSaveWrite>> {
        let ProjectSaveRequest {
            project_id,
            check,
            asked_by,
        } = request;
        let path = self.loaded_project_file(project_id)?.to_path_buf();
        if !self.is_document_dirty(&path) {
            return Ok(SaveStep::NothingToWrite);
        }
        // Behind its own running write it is queued, and checked when it runs.
        if !self.document_saves.is_store_writing(&path) {
            self.may_project_save_start(project_id, &path, answers.left.as_ref())?;
        }
        let save = match self.save_to_store(&path, None, asked_by, answers.store)? {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(step),
        };
        let plan = self.plan_project_write(project_id, answers.defaults.clone())?;
        Ok(SaveStep::Write(Box::new(ProjectSaveWrite {
            save,
            plan,
            expect: self.save_expectation(check, &path, false),
            recorded: self.document_saves.baseline(&path),
        })))
    }

    /// The write would race a move of the project's folder: it can land in
    /// the old folder before the re-key and never reach the new one.
    fn may_project_save_start(
        &self,
        project_id: ProjectId,
        path: &Path,
        moved_away: Option<&MovedProjectDir>,
    ) -> Result<()> {
        let start = SaveStart {
            path,
            order: save_order::PROJECT,
            queued_before: None,
            moved_away,
        };
        (self.may_save_start(&start)).map_err(|why| anyhow!(why.save_line(path)))?;
        self.refuse_project_save(project_id)
    }

    /// The worker of a project's save reported `done` at `now`. First,
    /// whatever the write's own result: a library the worker created is on
    /// disk, so the project must list it and drop it from the pending set, or
    /// the next save would fail on "already exists". Then the write's end.
    /// Last why a library is missing, so that a Save All names that reason.
    pub(crate) fn land_project_save(
        &mut self,
        done: ProjectSaveDone,
        asked_by: Option<Subject>,
        now: SystemTime,
    ) -> ProjectLanding {
        let ProjectSaveDone {
            project_id,
            path,
            sequence,
            bytes,
            libraries,
            result,
        } = done;
        self.project_write_reported(&path);
        let libraries: Vec<_> = (libraries.into_iter())
            .map(|created| self.land_created_library(project_id, &path, created))
            .collect();
        let saved = CommitBytes {
            bytes: std::sync::Arc::new(bytes),
            sequence,
            asked_by,
        };
        let end = match self.project_save_ended(&path, sequence, result) {
            ProjectWriteEnd::Written => self.settle_project_write(project_id, &path, &saved, now),
            end => ProjectEnd::NotWritten(end),
        };
        let unmade = unmade_libraries(&path, &libraries);
        if let Some(why) = &unmade {
            self.store_save_failed(path.clone(), why.clone());
        }
        ProjectLanding {
            project_id,
            path,
            libraries,
            saved,
            end,
            unmade,
        }
    }

    fn land_created_library(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        created: LibraryCreated,
    ) -> LibraryLanding {
        let LibraryCreated {
            library_id,
            spec,
            result,
            lfs_rules_skipped,
        } = created;
        let end = match result {
            Err(why) => LibraryEnd::StaysPending(why),
            Ok(()) if self.register_created_library(project_id, path, library_id, &spec) => {
                LibraryEnd::Listed
            }
            Ok(()) => LibraryEnd::NotAskedFor,
        };
        LibraryLanding {
            library_id,
            spec,
            lfs_rules_skipped,
            end,
        }
    }

    /// The write `saved` landed: later saves compare with it, and the project
    /// is clean when it is still what was written.
    fn settle_project_write(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        saved: &CommitBytes,
        now: SystemTime,
    ) -> ProjectEnd {
        self.note_written_version(path, saved, now);
        let is_clean = self.project_save_landed(project_id, path, saved);
        let left = if is_clean {
            ProjectLeft::Clean
        } else if self.is_document_dirty(path) {
            ProjectLeft::Unsaved
        } else {
            ProjectLeft::Neither
        };
        ProjectEnd::Written {
            left,
            refiles: self.take_due_refiles(),
        }
    }
}

/// Why the project at `path` was written without some of its new libraries.
fn unmade_libraries(path: &Path, libraries: &[LibraryLanding]) -> Option<String> {
    let missing: Vec<String> = (libraries.iter())
        .filter_map(|library| match &library.end {
            LibraryEnd::StaysPending(why) => Some(format!("{} ({why})", library.spec.display_name)),
            LibraryEnd::Listed | LibraryEnd::NotAskedFor => None,
        })
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "{} was written without {} new librar{} that could not be created: {}",
            path.display(),
            missing.len(),
            if missing.len() == 1 { "y" } else { "ies" },
            missing.join("; ")
        )
    })
}

#[cfg(test)]
#[path = "project_save_tests.rs"]
mod tests;
