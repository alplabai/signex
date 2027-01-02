//! What the saves that go through the document store have in common
//! (ADR-0006): how a save is asked, what it needs from outside the core, and
//! the step it comes to. Each kind keeps the order of its own questions, in
//! a file of its own (`sheet_save.rs`, `diagram_save.rs`, ...).

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use signex_commands::admission::Subject;

use super::save_plan::{AdmittedSave, DiskCheck, SavePlan};
use super::save_start::{NotNow, SaveStart, save_order};
use super::spelling_save::names_own_file;
use super::write_start::no_store;
use super::{DocumentState, MovedProjectDir, ProjectId};
use crate::app::path_ops::PathOpId;

/// What a save still has to pass, by where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveTurn {
    /// Asked on a tab or by path: another open spelling of the file must not
    /// be overwritten by it (#1447). A sheet's only.
    Guarded,
    /// It waited for its folder to say whether two spellings are one file:
    /// that is asked again, and whether a restore started meanwhile. A
    /// sheet's only.
    AfterFolder,
    /// Save All, a Save As, an Overwrite, or a save that waited for a bind.
    Direct,
    /// It waited behind a write of its file. Path operations registered from
    /// this mark on wait for it (write-ledger M1).
    Queued(PathOpId),
}

/// One save of a sheet or a board as it was asked.
pub(crate) struct SaveRequest {
    pub(crate) target: PathBuf,
    /// The document's own path, under a Save As.
    pub(crate) save_as_from: Option<PathBuf>,
    pub(crate) check: DiskCheck,
    pub(crate) asked_by: Subject,
    pub(crate) turn: SaveTurn,
}

/// What the app says about the document store.
#[derive(Clone, Copy)]
pub(crate) struct StoreAnswers<'a> {
    /// Whether one is installed.
    pub(crate) has_store: bool,
    /// Whether the bind of a project's folder still runs.
    pub(crate) is_binding: &'a dyn Fn(ProjectId) -> bool,
}

/// The folder a rename moved away from a document and from the file its save
/// writes, while it is gone from the disk ([`SaveStart::moved_away`]).
#[derive(Default)]
pub(crate) struct LeftFolders {
    pub(crate) source: Option<MovedProjectDir>,
    pub(crate) target: Option<MovedProjectDir>,
}

/// One save of a block diagram or an Export Job as it was asked. Neither has
/// a Save As.
pub(crate) struct FileSaveRequest {
    pub(crate) path: PathBuf,
    pub(crate) check: DiskCheck,
    pub(crate) asked_by: Subject,
    /// It waited behind a write of its file, as [`SaveTurn::Queued`].
    pub(crate) queued_before: Option<PathOpId>,
}

/// What the save of a block diagram, an Export Job or a notebook page needs
/// from outside the core, and the write of a file no open document's save
/// makes.
pub(crate) struct FileSaveAnswers<'a> {
    pub(crate) store: StoreAnswers<'a>,
    /// As [`SaveStart::moved_away`].
    pub(crate) moved_away: Option<MovedProjectDir>,
}

/// What a save does next; `W` is what its kind writes.
pub(crate) enum SaveStep<W> {
    /// Its folder is asked whether two open spellings are one file; the save
    /// is kept until it answered.
    AsksTheFolder,
    /// The file holds the document already, or a save that waited behind a
    /// write found its document closed, saved by that write.
    NothingToWrite,
    /// As [`SavePlan::Queued`].
    Queued,
    /// As [`SavePlan::WaitsForBind`].
    WaitsForBind,
    /// As [`SavePlan::ReadFirst`].
    ReadFirst(Box<AdmittedSave>),
    Write(Box<W>),
}

impl SaveTurn {
    pub(crate) fn queued_before(self) -> Option<PathOpId> {
        match self {
            Self::Queued(mark) => Some(mark),
            Self::Guarded | Self::AfterFolder | Self::Direct => None,
        }
    }
}

impl SaveRequest {
    /// A save of the document at `target` to its own file.
    pub(crate) fn plain(target: PathBuf, asked_by: Subject, turn: SaveTurn) -> Self {
        Self {
            target,
            save_as_from: None,
            check: DiskCheck::Compare,
            asked_by,
            turn,
        }
    }

    /// A plain save the person chose to run over a changed file.
    pub(crate) fn overwriting(target: PathBuf, asked_by: Subject) -> Self {
        Self {
            check: DiskCheck::Overwrite,
            ..Self::plain(target, asked_by, SaveTurn::Direct)
        }
    }

    /// Save As of the document at `from`. Onto its own file, in any spelling
    /// (#2677), it is compared like Ctrl+S except that a file deleted or
    /// moved away is written; any other file gets a copy.
    pub(crate) fn save_as(from: PathBuf, target: PathBuf, asked_by: Subject) -> Self {
        let check = if names_own_file(&from, &target) {
            DiskCheck::CompareWritingMissing
        } else {
            DiskCheck::Compare
        };
        Self {
            check,
            save_as_from: (from != target).then_some(from),
            ..Self::plain(target, asked_by, SaveTurn::Direct)
        }
    }

    /// Where the document is open.
    pub(crate) fn source(&self) -> &Path {
        self.save_as_from.as_deref().unwrap_or(&self.target)
    }
}

impl DocumentState {
    /// Refuse a save of a sheet or a board while something moves either of
    /// its files: a rename or delete that would recreate one or lose these
    /// bytes (#859), a project folder's move, or a checkout the write would
    /// race.
    pub(super) fn may_request_start(
        &self,
        request: &SaveRequest,
        left: &LeftFolders,
    ) -> Result<()> {
        let files = [
            (request.source(), left.source.as_ref()),
            (request.target.as_path(), left.target.as_ref()),
        ];
        for (path, moved_away) in files {
            let start = SaveStart {
                path,
                order: save_order::SHEET,
                queued_before: request.turn.queued_before(),
                moved_away,
            };
            (self.may_save_start(&start)).map_err(|why| anyhow!(why.save_line(path)))?;
        }
        Ok(())
    }

    /// Whether the save of a block diagram or an Export Job may start now.
    pub(super) fn may_file_save_start(
        &self,
        request: &FileSaveRequest,
        moved_away: Option<&MovedProjectDir>,
    ) -> Result<(), NotNow> {
        self.may_save_start(&SaveStart {
            path: &request.path,
            order: save_order::DRAWING,
            queued_before: request.queued_before,
            moved_away,
        })
    }

    /// The stamp of a save that may start, or the step it takes instead. A
    /// save that waits is kept here ([`Self::plan_save`]).
    pub(super) fn save_to_store<W>(
        &mut self,
        target: &Path,
        save_as_from: Option<&Path>,
        asked_by: Subject,
        store: StoreAnswers<'_>,
    ) -> Result<ControlFlow<SaveStep<W>, AdmittedSave>> {
        if !store.has_store {
            return Err(no_store());
        }
        let plan = self.plan_save(target, save_as_from, asked_by, store.is_binding)?;
        Ok(match plan {
            SavePlan::Write(save) => ControlFlow::Continue(save),
            SavePlan::ReadFirst(save) => ControlFlow::Break(SaveStep::ReadFirst(Box::new(save))),
            SavePlan::Queued => ControlFlow::Break(SaveStep::Queued),
            SavePlan::WaitsForBind => ControlFlow::Break(SaveStep::WaitsForBind),
        })
    }
}
