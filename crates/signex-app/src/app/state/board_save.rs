//! The save of a board (ADR-0006) as one core operation of
//! [`DocumentState`], as `sheet_save.rs` is for a sheet. The app side is
//! `handlers/document_files/board_save.rs`.

use std::ops::ControlFlow;
use std::path::PathBuf;

use anyhow::Result;
use signex_types::object_id::IdSource;

use super::DocumentState;
use super::save_plan::{AdmittedSave, SaveExpect};
use super::save_step::{LeftFolders, SaveRequest, SaveStep, SaveTurn, StoreAnswers};
use crate::persist::ContentHash;

/// What a board's save needs from outside the core.
pub(crate) struct BoardSaveAnswers<'a> {
    pub(crate) store: StoreAnswers<'a>,
    pub(crate) left: LeftFolders,
    pub(crate) ids: &'a mut dyn IdSource,
}

/// The write of a board. It has no pictures to copy.
pub(crate) struct BoardSaveWrite {
    pub(crate) save: AdmittedSave,
    pub(crate) target: PathBuf,
    pub(crate) save_as_from: Option<PathBuf>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) revision: u64,
    pub(crate) expect: SaveExpect,
    /// What the board's file held when it was loaded or last saved.
    pub(crate) recorded: Option<ContentHash>,
}

impl DocumentState {
    /// The next step of the board save `request`. In this order: a save that
    /// waited and whose board closed; what refuses a start; whether the board
    /// is open and has anything to write; what refuses every save of it,
    /// before it waits for a bind or a running write; the store; the
    /// encoding. Nothing is written here and no token is taken.
    pub(crate) fn plan_board_save(
        &mut self,
        request: SaveRequest,
        answers: BoardSaveAnswers<'_>,
    ) -> Result<SaveStep<BoardSaveWrite>> {
        match request.turn {
            SaveTurn::Queued(_) if !self.holds_pcb(&request.target) => {
                return Ok(SaveStep::NothingToWrite);
            }
            SaveTurn::Queued(_) | SaveTurn::Direct => {}
            // Only a sheet's save is kept for its folder's answer, so a board
            // never skips that question unsaid.
            SaveTurn::Guarded | SaveTurn::AfterFolder => anyhow::bail!(
                "{} was not saved: a board's save cannot ask its folder about other spellings \
                 of the file",
                request.target.display()
            ),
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
        let is_save_as = save_as_from.is_some();
        if !self.holds_pcb(&source) {
            anyhow::bail!("no open PCB at {}", source.display());
        }
        // A clean board must not rewrite the open-time snapshot over a file
        // another tool changed.
        if !is_save_as && !self.is_document_dirty(&source) {
            return Ok(SaveStep::NothingToWrite);
        }
        self.saveable_board(&source)?;
        let stored =
            self.save_to_store(&target, save_as_from.as_deref(), asked_by, answers.store)?;
        let save = match stored {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(step),
        };
        // A copy gets an id of its own (#2172).
        let is_copy = is_save_as && !self.is_one_file(&source, &target);
        let copy_id = is_copy.then(|| answers.ids.next_id());
        let expect = self.save_expectation(check, &target, is_save_as);
        Ok(SaveStep::Write(Box::new(BoardSaveWrite {
            save,
            bytes: self.encode_board(&source, copy_id)?,
            revision: self.pcb_revisions.get(&source).copied().unwrap_or(0),
            recorded: self.recorded_version(expect, &source),
            expect,
            target,
            save_as_from,
        })))
    }
}

#[cfg(test)]
#[path = "board_save_tests.rs"]
mod tests;
