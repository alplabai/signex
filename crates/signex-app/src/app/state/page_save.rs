//! The saves of a Design Notebook's files (ADR-0006) as core operations of
//! [`DocumentState`], as `sheet_save.rs` is for a sheet: the notebook, the
//! design report, and the files a notebook command leaves. What each writes
//! is `page_saves.rs`. The app side is `document_files/page_save.rs`.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Result, anyhow};
use signex_commands::admission::Subject;
use signex_notebook::{DesignIndex, NotebookFileError};

use super::page_saves::{PageExpect, PagePlan};
use super::save_plan::{AdmittedSave, DiskCheck, SaveExpect};
use super::save_start::{SaveStart, save_order};
use super::save_step::{FileSaveAnswers, SaveStep, StoreAnswers};
use super::{DocumentState, MovedProjectDir, ProjectId};
use crate::app::core::ports::admission::EffectTarget;
use crate::persist::ContentHash;

/// One file to write whole.
#[derive(Debug, Clone, PartialEq)]
pub struct PageFile {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub expect: PageExpect,
}

/// The write of one file, admitted with every folder it may have to make.
pub(crate) struct PageWrite {
    pub(crate) path: PathBuf,
    pub(crate) bytes: Vec<u8>,
    /// The version the write is made from, and how the store takes it.
    pub(crate) recorded: Option<ContentHash>,
    pub(crate) expect: SaveExpect,
    pub(crate) save: AdmittedSave,
    /// The folders to make first, the outermost first.
    pub(crate) folders: Vec<AdmittedSave>,
}

/// The write of a notebook or a report.
pub(crate) struct HeldPageWrite {
    pub(crate) project_id: ProjectId,
    /// What the file holds once it landed.
    pub(crate) text: String,
    pub(crate) write: PageWrite,
}

/// One save of a notebook as it was asked.
pub(crate) struct NotebookSave {
    pub(crate) project_id: ProjectId,
    /// Where its project puts it now
    /// ([`DocumentState::follow_notebook_folder`]).
    pub(crate) path: PathBuf,
    pub(crate) check: DiskCheck,
    pub(crate) asked_by: Subject,
}

/// What the save of a notebook needs from outside the core.
pub(crate) struct NotebookSaveAnswers<'a> {
    pub(crate) file: FileSaveAnswers<'a>,
    /// The project's last notebook read.
    pub(crate) design: &'a DesignIndex,
    pub(crate) now: SystemTime,
    /// Told when a lost write that did land reads back with an error; the
    /// save goes on.
    pub(crate) unreadable: &'a dyn Fn(NotebookFileError),
}

/// Why a notebook is not written.
#[derive(Debug)]
pub(crate) enum NotebookNotSaved {
    /// There is nothing to begin: a branch switch, a save that runs, no text.
    NothingBegun(String),
    /// Its write was refused; the notebook keeps why.
    Refused(anyhow::Error),
}

impl PageExpect {
    /// The version recorded for the write's job, and how the store takes it.
    fn parts(self) -> (Option<ContentHash>, SaveExpect) {
        match self {
            Self::New => (None, SaveExpect::Recorded),
            Self::AsRead(hash) => (Some(hash), SaveExpect::RecordedOrAbsent),
            Self::Exactly(hash) => (Some(hash), SaveExpect::Recorded),
            Self::Shown(seen) => (None, SaveExpect::Seen(seen)),
            Self::Found => (None, SaveExpect::Found),
        }
    }
}

impl DocumentState {
    /// The next step of the notebook save `request`. The ids of its
    /// references are stored, and a lost write is settled, before the text
    /// and what it may replace are planned: both are part of the plan. Then
    /// what refuses a start, and the store. A save that is written is noted,
    /// and another one is refused until it lands; one that waits is not.
    pub(crate) fn plan_notebook_page(
        &mut self,
        request: NotebookSave,
        answers: NotebookSaveAnswers<'_>,
    ) -> Result<SaveStep<HeldPageWrite>, NotebookNotSaved> {
        let NotebookSave {
            project_id: id,
            path,
            check,
            asked_by,
        } = request;
        (self.refuse_during_branch_switch(&path))
            .map_err(|why| NotebookNotSaved::NothingBegun(why.to_string()))?;
        self.store_notebook_reference_ids(id, answers.design);
        if let Err(error) = self.settle_lost_notebook_save(id, &path, answers.now) {
            (answers.unreadable)(error);
        }
        let replaces_shown = check == DiskCheck::Overwrite;
        let plan = (self.plan_notebook_save(id, &path, replaces_shown))
            .map_err(NotebookNotSaved::NothingBegun)?;

        let step = self.held_page_step(id, path, plan, asked_by, answers.file);
        let step = step.map_err(|error| {
            self.note_notebook_not_saved(id, format!("{error:#}"));
            NotebookNotSaved::Refused(error)
        })?;
        if matches!(step, SaveStep::Write(_)) {
            self.note_notebook_saving(id);
        }
        Ok(step)
    }

    /// The next step of the save of the report held at `path`.
    pub(crate) fn plan_report_page(
        &mut self,
        path: &Path,
        asked_by: Subject,
        answers: FileSaveAnswers<'_>,
    ) -> Result<SaveStep<HeldPageWrite>> {
        let (id, plan) = (self.plan_report_save(path))
            .ok_or_else(|| anyhow!("no design report is held at {}", path.display()))?;
        self.held_page_step(id, path.to_path_buf(), plan, asked_by, answers)
    }

    /// The writes of a notebook command's `files` for `asked_by`: every file
    /// is admitted before the first folder is, and all before one is begun.
    /// They never wait: the command is refused and run again. `moved_away`
    /// is asked as [`SaveStart::moved_away`].
    pub(crate) fn plan_command_pages(
        &self,
        files: Vec<PageFile>,
        asked_by: &Subject,
        store: StoreAnswers<'_>,
        moved_away: &dyn Fn(&Path) -> Option<MovedProjectDir>,
    ) -> Result<Vec<PageWrite>> {
        let mut admitted = Vec::with_capacity(files.len());
        for file in files {
            self.may_page_start(&file.path, moved_away(&file.path).as_ref())?;
            anyhow::ensure!(store.has_store, "no document store is installed");
            let save = self.admit_command_write(&file.path, asked_by, store.is_binding)?;
            admitted.push((file, save));
        }
        (admitted.into_iter())
            .map(|(file, save)| self.page_write(file, save))
            .collect()
    }

    fn held_page_step(
        &mut self,
        project_id: ProjectId,
        path: PathBuf,
        plan: PagePlan,
        asked_by: Subject,
        answers: FileSaveAnswers<'_>,
    ) -> Result<SaveStep<HeldPageWrite>> {
        self.may_page_start(&path, answers.moved_away.as_ref())?;
        let save = match self.save_to_store(&path, None, asked_by, answers.store)? {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(step),
        };
        let PagePlan { text, expect } = plan;
        let file = PageFile {
            path,
            bytes: text.clone().into_bytes(),
            expect,
        };
        let write = self.page_write(file, save)?;
        Ok(SaveStep::Write(Box::new(HeldPageWrite {
            project_id,
            text,
            write,
        })))
    }

    fn may_page_start(&self, path: &Path, moved_away: Option<&MovedProjectDir>) -> Result<()> {
        let start = SaveStart {
            path,
            order: save_order::PAGE,
            queued_before: None,
            moved_away,
        };
        (self.may_save_start(&start)).map_err(|why| anyhow!(why.save_line(path)))
    }

    fn page_write(&self, file: PageFile, save: AdmittedSave) -> Result<PageWrite> {
        let PageFile {
            path,
            bytes,
            expect,
        } = file;
        let folders = match expect {
            // Its folder held the file when it was read.
            PageExpect::Exactly(_) => Vec::new(),
            _ => self.admit_page_folders(&path, &save.asked_by)?,
        };
        let (recorded, expect) = expect.parts();
        Ok(PageWrite {
            path,
            bytes,
            recorded,
            expect,
            save,
            folders,
        })
    }

    /// The stamps of the folders between the project folder and `path`, the
    /// outermost first; the project folder itself is not one of them.
    fn admit_page_folders(&self, path: &Path, asked_by: &Subject) -> Result<Vec<AdmittedSave>> {
        let place = self.save_place(path, None);
        let mut folders: Vec<&Path> = (path.ancestors().skip(1))
            .take_while(|at| *at != place.folder && at.starts_with(&place.folder))
            .collect();
        folders.reverse();
        (folders.into_iter())
            .map(|folder| self.admit_save(folder, &place, asked_by.clone(), EffectTarget::Exact))
            .collect()
    }
}

#[cfg(test)]
#[path = "page_save_tests.rs"]
mod tests;
