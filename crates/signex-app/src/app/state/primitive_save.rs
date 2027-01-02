//! The start of a symbol's or footprint's save (ADR-0006) as two core
//! operations of [`DocumentState`]. [`DocumentState::let_primitive_save_in`]
//! asks everything that can refuse it, leave to write its library last, and
//! only its answer begins the write: taking what the save writes marks the
//! draft saved, so nothing may refuse after that. The app side is
//! `dispatch/library/editor/primitive_save.rs`.

use std::path::Path;

use chrono::{DateTime, Utc};
use signex_commands::admission::Subject;
use uuid::Uuid;

use super::save_start::{NotNow, SaveStart, save_order};
use super::save_step::StoreAnswers;
use super::{
    DocumentState, MovedProjectDir, NotLetIn, PrimitiveRefusal, PrimitiveSnapshot, SaveCause,
};
use crate::app::core::ports::admission::Admitted;
use crate::app::core::save_refusal::LibraryRefusal;
use crate::persist::{InFlight, SaveClaim};

/// What the save of a symbol or footprint needs from outside the core. `P`
/// is the leave to write its library.
pub(crate) struct PrimitiveSaveAnswers<'a, P> {
    /// A shell with no store admits nothing into a project's folder.
    pub(crate) store: StoreAnswers<'a>,
    /// As [`SaveStart::moved_away`].
    pub(crate) moved_away: Option<&'a MovedProjectDir>,
    /// Why its library takes no save of it.
    pub(crate) library: Option<LibraryRefusal>,
    /// Asks for leave to write the library that holds the file.
    pub(crate) permit: &'a dyn Fn() -> anyhow::Result<P>,
}

/// Why a symbol's or footprint's save did not begin. The draft is as it was.
#[derive(Debug)]
pub(crate) enum PrimitiveNotSaved {
    /// Its project's folder does not take it.
    NotLetIn(NotLetIn),
    NotNow(NotNow),
    Refused(PrimitiveRefusal),
    /// Its library gave no leave.
    NoPermit(anyhow::Error),
}

/// A save nothing refuses any more; only [`DocumentState`] makes one.
pub(crate) struct PrimitiveLetIn<'a, P> {
    path: &'a Path,
    stamp: Option<Admitted>,
    permit: P,
}

/// A save that has begun: the draft counts as saved from here, the document
/// once the write lands.
pub(crate) struct PrimitiveSaveWrite<P> {
    pub(crate) snapshot: PrimitiveSnapshot,
    /// What the draft wears until another save of it begins.
    pub(crate) generation: u64,
    pub(crate) claim: SaveClaim,
    /// Keeps a quit waiting for the write.
    pub(crate) in_flight: InFlight,
    pub(crate) permit: P,
}

impl DocumentState {
    /// Whether the symbol or footprint at `path` may be saved for `cause`.
    /// In this order: its project's folder; what refuses a start; its
    /// library and its repair; leave to write the library.
    pub(crate) fn let_primitive_save_in<'a, P>(
        &self,
        path: &'a Path,
        cause: SaveCause,
        asked_by: &Subject,
        answers: PrimitiveSaveAnswers<'_, P>,
    ) -> Result<PrimitiveLetIn<'a, P>, PrimitiveNotSaved> {
        let store = answers.store;
        let stamp = if store.has_store {
            (self.let_into_project_folder(path, asked_by, store.is_binding))
                .map_err(PrimitiveNotSaved::NotLetIn)?
        } else {
            None
        };
        // A rename or delete still moving this file would recreate it (#859);
        // a write into a folder being renamed can land in the old one and
        // never reach the new one.
        let start = SaveStart {
            path,
            order: save_order::PRIMITIVE,
            queued_before: None,
            moved_away: answers.moved_away,
        };
        (self.may_save_start(&start)).map_err(PrimitiveNotSaved::NotNow)?;
        if let Some(refusal) = self.primitive_save_refusal(path, cause, answers.library) {
            return Err(PrimitiveNotSaved::Refused(refusal));
        }
        let permit = (answers.permit)().map_err(PrimitiveNotSaved::NoPermit)?;
        Ok(PrimitiveLetIn {
            path,
            stamp,
            permit,
        })
    }

    /// Begin the write of the save `let_in`, at `now`; `kept` is as in
    /// [`Self::take_primitive_snapshot`]. Refused only when no editor holds
    /// the file.
    pub(crate) fn begin_primitive_write<P>(
        &mut self,
        let_in: PrimitiveLetIn<'_, P>,
        now: DateTime<Utc>,
        kept: &[Uuid],
    ) -> anyhow::Result<PrimitiveSaveWrite<P>> {
        let PrimitiveLetIn {
            path,
            stamp,
            permit,
        } = let_in;
        let generation = self.document_saves.mint_generation();
        let snapshot = self.take_primitive_snapshot(path, now, generation, kept)?;
        // The container write may add or replace a listed `.snxsym` /
        // `.snxfpt` without changing the path set (#111).
        self.project_fs.invalidate();
        Ok(PrimitiveSaveWrite {
            snapshot,
            generation,
            claim: self.document_saves.claim(path, stamp),
            in_flight: self.document_saves.begin_work(path.to_path_buf()),
            permit,
        })
    }
}

#[cfg(test)]
#[path = "primitive_save_tests.rs"]
mod tests;
