//! The save of a sheet (ADR-0006) as one core operation of
//! [`DocumentState`]: whether it is refused, waits, has nothing to write, or
//! is written, and with what. The order of its questions is part of its
//! outcome and lives here alone. The app side, which answers what only it
//! can see and carries the step out, is
//! `handlers/document_files/sheet_save.rs`.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use signex_types::image_asset::PendingImageCopy;
use signex_types::object_id::IdSource;
use signex_types::project::HoistCollision;
use signex_types::schematic::TextProbe;

use super::DocumentState;
use super::project_bodies::SheetForm;
use super::save_plan::{AdmittedSave, SaveExpect};
use super::save_step::{LeftFolders, SaveRequest, SaveStep, SaveTurn, StoreAnswers};
use super::spelling_save::SpellingGuard;
use super::step_lease::AskLease;
use crate::persist::ContentHash;

/// What a sheet's save needs from outside the core.
pub(crate) struct SaveAnswers<'a> {
    pub(crate) store: StoreAnswers<'a>,
    pub(crate) left: LeftFolders,
    pub(crate) lease: AskLease<'a>,
    pub(crate) ids: &'a mut dyn IdSource,
    pub(crate) measure: &'a mut dyn FnMut(&TextProbe<'_>) -> Option<f64>,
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

impl SheetSaveWrite {
    /// Whether the write encodes the sheet again: a copy may land under
    /// another name, which the sheet must then say (#3275).
    pub(crate) fn encodes_again(&self) -> bool {
        !self.copies.is_empty()
    }
}

/// Begin a sheet's picture `copies` and its `write`, and run them one after
/// the other by `then`. The write is begun, its token taken, before a copy
/// runs: a quit waits for both, and the sheet stays unsaved while a copy is
/// still owed (#3249).
pub(crate) fn copies_then_write<H, T>(
    host: &mut H,
    copies: impl FnOnce(&mut H) -> T,
    write: impl FnOnce(&mut H) -> T,
    then: impl FnOnce(T, T) -> T,
) -> T {
    let copies = copies(host);
    let write = write(host);
    then(copies, write)
}

/// What [`DocumentState::plan_sheet_save`] came to.
pub(crate) struct PlannedSheetSave {
    /// Its project's table holds another body under a ref of the sheet, so
    /// the sheet keeps its bodies. To be said, also when `next` is refused.
    pub(crate) collision: Option<HoistCollision>,
    pub(crate) next: Result<SaveStep<SheetSaveWrite>>,
}

/// A sheet encoded for one save.
struct EncodedSheet {
    form: SheetForm,
    bytes: Vec<u8>,
    revision: u64,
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
    ) -> Result<SaveStep<SheetSaveWrite>> {
        if let Some(step) = self.sheet_save_turn(&request)? {
            return Ok(step);
        }
        self.may_request_start(&request, &answers.left)?;
        let source = request.source().to_path_buf();
        let SaveRequest {
            target,
            save_as_from,
            check,
            asked_by,
            turn: _,
        } = request;
        let stored =
            self.save_to_store(&target, save_as_from.as_deref(), asked_by, answers.store)?;
        let save = match stored {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(step),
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
        Ok(SaveStep::Write(Box::new(SheetSaveWrite {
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
    fn sheet_save_turn(
        &mut self,
        request: &SaveRequest,
    ) -> Result<Option<SaveStep<SheetSaveWrite>>> {
        let path = request.target.as_path();
        let guard = match request.turn {
            SaveTurn::Queued(_) if !self.engines.contains_key(path) => {
                return Ok(Some(SaveStep::NothingToWrite));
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
                Ok(Some(SaveStep::AsksTheFolder))
            }
        }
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
