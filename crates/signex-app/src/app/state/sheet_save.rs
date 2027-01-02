//! The save of a sheet (ADR-0006) as one core operation of
//! [`DocumentState`]: whether it is refused, waits, has nothing to write, or
//! is written, and with what. The order of its questions is part of its
//! outcome and lives here alone. The app side, which answers what only it
//! can see and carries the step out, is
//! `handlers/document_files/sheet_save.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use signex_commands::admission::Subject;
use signex_types::image_asset::PendingImageCopy;
use signex_types::object_id::IdSource;
use signex_types::project::HoistCollision;
use signex_types::schematic::TextProbe;

use super::project_bodies::SheetForm;
use super::save_plan::{AdmittedSave, DiskCheck, SaveExpect, SavePlan};
use super::save_start::{SaveStart, save_order};
use super::spelling_save::{SpellingGuard, names_own_file};
use super::step_lease::AskLease;
use super::write_start::no_store;
use super::{DocumentState, MovedProjectDir, ProjectId};
use crate::app::path_ops::PathOpId;
use crate::persist::ContentHash;

/// What a save of a sheet still has to pass, by where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveTurn {
    /// Asked on a tab or by path: another open spelling of the file must not
    /// be overwritten by it (#1447).
    Guarded,
    /// It waited for its folder to say whether two spellings are one file:
    /// that is asked again, and whether a restore started meanwhile.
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

/// What a sheet's save needs from outside the core.
pub(crate) struct SaveAnswers<'a> {
    /// Whether a document store is installed.
    pub(crate) has_store: bool,
    /// Whether the bind of a project's folder still runs.
    pub(crate) is_binding: &'a dyn Fn(ProjectId) -> bool,
    /// The folder a rename moved away from the sheet and from its target,
    /// while it is gone from the disk ([`SaveStart::moved_away`]).
    pub(crate) left_source: Option<MovedProjectDir>,
    pub(crate) left_target: Option<MovedProjectDir>,
    pub(crate) lease: AskLease<'a>,
    pub(crate) ids: &'a mut dyn IdSource,
    pub(crate) measure: &'a mut dyn FnMut(&TextProbe<'_>) -> Option<f64>,
}

/// What the save of a sheet does next.
pub(crate) enum SheetSaveStep {
    /// Its folder is asked whether two open spellings are one file; the save
    /// is kept until it answered.
    AsksTheFolder,
    /// It waited behind a write, and its sheet closed meanwhile, saved by
    /// that write: done.
    NothingToWrite,
    /// As [`SavePlan::Queued`].
    Queued,
    /// As [`SavePlan::WaitsForBind`].
    WaitsForBind,
    /// As [`SavePlan::ReadFirst`].
    ReadFirst(Box<AdmittedSave>),
    Write(Box<SheetSaveWrite>),
}

/// The write of a sheet: the token is taken first, then `copies` run, then
/// `bytes` are written.
pub(crate) struct SheetSaveWrite {
    pub(crate) save: AdmittedSave,
    /// Where the sheet is open; not `target` under a Save As.
    pub(crate) source: PathBuf,
    pub(crate) target: PathBuf,
    pub(crate) save_as_from: Option<PathBuf>,
    pub(crate) form: SheetForm,
    pub(crate) bytes: Vec<u8>,
    pub(crate) revision: u64,
    pub(crate) expect: SaveExpect,
    /// What the sheet's file held when it was loaded or last saved.
    pub(crate) recorded: Option<ContentHash>,
    /// The pictures written into the target's project before the sheet.
    pub(crate) copies: Vec<PendingImageCopy>,
}

/// What [`DocumentState::plan_sheet_save`] came to.
pub(crate) struct PlannedSheetSave {
    /// Its project's table holds another body under a ref of the sheet, so
    /// the sheet keeps its bodies. To be said, also when `next` is refused.
    pub(crate) collision: Option<HoistCollision>,
    pub(crate) next: Result<SheetSaveStep>,
}

/// A sheet encoded for one save.
struct EncodedSheet {
    form: SheetForm,
    bytes: Vec<u8>,
    revision: u64,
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
    /// The next step of the sheet save `request`. In this order, each before
    /// anything the later ones change: another spelling of the file; what
    /// refuses a start; the store, which may queue the save or keep it for a
    /// bind; the bodies its project's table takes; the encoding; the picture
    /// copies. Nothing is written here and no token is taken.
    pub(crate) fn plan_sheet_save(
        &mut self,
        request: SaveRequest,
        mut answers: SaveAnswers<'_>,
    ) -> PlannedSheetSave {
        let mut collision = None;
        let next = self.sheet_save_step(request, &mut answers, &mut collision);
        PlannedSheetSave { collision, next }
    }

    fn sheet_save_step(
        &mut self,
        request: SaveRequest,
        answers: &mut SaveAnswers<'_>,
        collision: &mut Option<HoistCollision>,
    ) -> Result<SheetSaveStep> {
        if let Some(step) = self.sheet_save_turn(&request)? {
            return Ok(step);
        }
        self.may_sheet_save_start(&request, answers)?;
        if !answers.has_store {
            return Err(no_store());
        }
        let source = request.source().to_path_buf();
        let SaveRequest {
            target,
            save_as_from,
            check,
            asked_by,
            turn: _,
        } = request;
        let plan = self.plan_save(
            &target,
            save_as_from.as_deref(),
            asked_by,
            answers.is_binding,
        )?;
        let save = match plan {
            SavePlan::Write(save) => save,
            SavePlan::ReadFirst(save) => return Ok(SheetSaveStep::ReadFirst(Box::new(save))),
            SavePlan::Queued => return Ok(SheetSaveStep::Queued),
            SavePlan::WaitsForBind => return Ok(SheetSaveStep::WaitsForBind),
        };
        let is_save_as = save_as_from.is_some();
        let refs_only = self
            .bodies_of_sheet_save(&source, is_save_as, answers.lease)
            .unwrap_or_else(|found| {
                *collision = Some(found);
                None
            });
        let form = self.sheet_form((&source, &target), is_save_as, refs_only, &mut *answers.ids);
        let sheet = self.encoded_sheet(&source, form, &mut *answers.measure)?;
        let copies = self.image_copies_of_save(&source, &target, answers.lease);
        let expect = self.save_expectation(check, &target, is_save_as);
        Ok(SheetSaveStep::Write(Box::new(SheetSaveWrite {
            save,
            recorded: self.recorded_version(expect, &source),
            expect,
            form: sheet.form,
            bytes: sheet.bytes,
            revision: sheet.revision,
            copies,
            source,
            target,
            save_as_from,
        })))
    }

    /// The step of a save that ends or waits before it is checked at all.
    fn sheet_save_turn(&mut self, request: &SaveRequest) -> Result<Option<SheetSaveStep>> {
        let path = request.target.as_path();
        let guard = match request.turn {
            SaveTurn::Queued(_) if !self.engines.contains_key(path) => {
                return Ok(Some(SheetSaveStep::NothingToWrite));
            }
            SaveTurn::Queued(_) | SaveTurn::Direct => return Ok(None),
            SaveTurn::Guarded => self.spelling_guard(path)?,
            SaveTurn::AfterFolder => self.waited_save_guard(path)?,
        };
        match guard {
            SpellingGuard::Clear => Ok(None),
            SpellingGuard::AskTheFolder => {
                let asked_by = request.asked_by.clone();
                self.dir_case.defer_save(path.to_path_buf(), asked_by);
                Ok(Some(SheetSaveStep::AsksTheFolder))
            }
        }
    }

    /// Refuse a save while something moves either of its files: a rename or
    /// delete that would recreate one or lose these bytes (#859), a project
    /// folder's move, or a checkout the write would race.
    fn may_sheet_save_start(&self, request: &SaveRequest, answers: &SaveAnswers<'_>) -> Result<()> {
        let files = [
            (request.source(), answers.left_source.as_ref()),
            (request.target.as_path(), answers.left_target.as_ref()),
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

    /// The open sheet at `source` encoded in `form`.
    fn encoded_sheet(
        &self,
        source: &Path,
        form: SheetForm,
        measure: impl FnMut(&TextProbe<'_>) -> Option<f64>,
    ) -> Result<EncodedSheet> {
        let engine = (self.engines.get(source))
            .with_context(|| format!("no open schematic at {}", source.display()))?;
        let text = (self.encode_sheet(engine, &form, measure))
            .with_context(|| format!("encode schematic {}", source.display()))?;
        Ok(EncodedSheet {
            form,
            bytes: text.into_bytes(),
            revision: engine.revision(),
        })
    }
}

#[cfg(test)]
#[path = "sheet_save_tests.rs"]
mod tests;
