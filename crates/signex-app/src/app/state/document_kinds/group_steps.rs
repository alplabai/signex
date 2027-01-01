//! What the undo and redo of a group asks a kind whose steps can carry one
//! (#2366). The rules are in `app/undo_groups.rs`. Nothing here takes a
//! member for a sheet or a board, or for a document at all: a part of a
//! project can be one too.

use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, StepMark, UndoGroupId};

use super::document_kinds;
use crate::app::Signex;
use crate::app::core::undo_groups::UndoGroupSheets;
use crate::app::state::DocumentState;

/// One undo (`undo`) or redo of a group.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GroupMove {
    pub(crate) group: UndoGroupId,
    pub(crate) undo: bool,
}

/// A kind's side of a group's undo and redo.
pub(crate) trait GroupSteps: Sync {
    /// When the members of this kind step, and where a refusal names them:
    /// the lower turn first. Parts of a project go after every document. No
    /// two kinds share a turn.
    fn turn(&self) -> u8;

    /// The members of this kind `recorded` names, in its order.
    fn members<'a>(&self, recorded: &'a UndoGroupSheets) -> &'a [PathBuf];

    /// The list [`Self::members`] reads, to record more of them.
    fn members_mut<'a>(&self, recorded: &'a mut UndoGroupSheets) -> &'a mut Vec<PathBuf>;

    /// Put the plain steps the open documents of this kind recorded after
    /// `mark` into `group`; the documents that had one.
    fn group_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        group: UndoGroupId,
    ) -> Vec<PathBuf>;

    /// The open documents of this kind an undo of `group` could reach.
    fn holders(&self, docs: &DocumentState, group: UndoGroupId) -> Vec<PathBuf>;

    /// Does a history of this kind, open or parked, hold `group` on its undo
    /// or its redo side?
    fn history_holds(&self, docs: &DocumentState, group: UndoGroupId) -> bool;

    /// Does a group of members of this kind alone step on a route of its
    /// own (`state/sheet_change/group.rs`)?
    fn steps_alone(&self) -> bool;

    /// What `step` does with the member at `path`. `owed` is false for a
    /// redo of a member the undo did not revert. Writes nothing.
    fn place(&self, docs: &DocumentState, path: &Path, step: GroupMove, owed: bool) -> MemberPlace;

    /// Step the `members` a plan moves.
    fn step(&self, app: &mut Signex, members: &[PathBuf], step: GroupMove) -> SteppedMembers;
}

/// What a step does with one member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberPlace {
    Moves,
    Blocks,
    OutOfReach,
    /// A redo owes nothing to a member the undo did not revert.
    OwesNothing,
}

impl MemberPlace {
    pub(crate) fn of(moves: bool, blocks: bool, owed: bool) -> Self {
        if moves {
            Self::Moves
        } else if blocks {
            Self::Blocks
        } else if owed {
            Self::OutOfReach
        } else {
            Self::OwesNothing
        }
    }
}

/// What a step did to the members of one kind.
#[derive(Debug, Default)]
#[must_use = "record what moved, and settle the sheet in view"]
pub(crate) struct SteppedMembers {
    /// The members that moved, in order.
    pub(crate) moved: Vec<PathBuf>,
    /// The patch of the sheet in view, which settles once every member of
    /// the group stepped.
    pub(crate) in_view: Option<DocumentPatch>,
}

/// The kinds whose steps can carry a group, by their turn.
pub(crate) fn group_steppers() -> Vec<&'static dyn GroupSteps> {
    let kinds = document_kinds().into_iter();
    let mut steppers: Vec<_> = kinds.filter_map(|kind| kind.group_steps()).collect();
    steppers.sort_by_key(|stepper| stepper.turn());
    steppers
}

/// Every member `recorded` names, of whichever kind, by the kinds' turns.
pub(crate) fn recorded_members(recorded: &UndoGroupSheets) -> Vec<PathBuf> {
    (group_steppers().into_iter())
        .flat_map(|stepper| stepper.members(recorded))
        .cloned()
        .collect()
}
