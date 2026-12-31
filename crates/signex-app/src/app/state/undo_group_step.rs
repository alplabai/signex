//! The undo and redo of a group that holds board steps as well as sheet
//! steps (#2366), as core operations of [`DocumentState`]: the plan, which
//! writes nothing, then the steps of the sheets, then the record. The shell
//! half, which steps the boards and repaints, is `app/undo_groups.rs`; its
//! module docs hold the rules. A group of sheets alone is
//! `state/sheet_change/group.rs`.

use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, EngineError, UndoGroupId};
use signex_i18n_ids::Translatable;

use super::DocumentState;
use crate::app::UndoGroupSheets;
use crate::app::undo_groups::{StepDirection, step_sheet_run};

/// The members of a mixed group a step moves, all of them or none.
#[derive(Debug, Default)]
pub(crate) struct MixedGroupPlan {
    pub(crate) sheets: Vec<PathBuf>,
    pub(crate) boards: Vec<PathBuf>,
}

/// Why a mixed group does not step. Nothing moved.
#[derive(Debug)]
pub(crate) enum MixedGroupRefusal {
    /// These `files` have a later step above the group's; `noun` names it.
    Blocked {
        noun: &'static str,
        files: Vec<PathBuf>,
    },
    /// A member is closed or no longer holds the step (#2760).
    OutOfReach(Translatable),
    /// No such group, or no member owes the step.
    NothingToStep,
}

/// What the step did to the sheets, in order.
#[derive(Debug, Default)]
#[must_use = "repaint the sheets and log the errors"]
pub(crate) struct MixedSheetSteps {
    /// The active sheet's patch, for the caller to settle.
    pub(crate) active: Option<DocumentPatch>,
    /// The other sheets that moved, their dirty marks settled.
    pub(crate) members: Vec<(PathBuf, DocumentPatch)>,
    /// Every sheet that moved, the active one included.
    pub(crate) moved: Vec<PathBuf>,
    pub(crate) errors: Vec<EngineError>,
}

/// What a step does with one member.
enum Place {
    Moves,
    Blocks,
    OutOfReach,
    /// A redo owes nothing to a member the undo did not revert.
    OwesNothing,
}

impl Place {
    fn of(moves: bool, blocks: bool, owed: bool) -> Self {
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

impl DocumentState {
    /// Which members of `group` an undo (`undo`) or a redo moves, or why it
    /// moves none: a later step on any member, then a member out of reach.
    pub(crate) fn plan_mixed_group(
        &self,
        group: UndoGroupId,
        undo: bool,
    ) -> Result<MixedGroupPlan, MixedGroupRefusal> {
        let Some(recorded) = self.undo_groups.get(&group) else {
            return Err(MixedGroupRefusal::NothingToStep);
        };
        let mut plan = MixedGroupPlan::default();
        let (mut blocked, mut out_of_reach) = (Vec::new(), Vec::new());
        for path in &recorded.live {
            match self.sheet_place(path, group, undo, recorded) {
                Place::Moves => plan.sheets.push(path.clone()),
                Place::Blocks => blocked.push(path.clone()),
                Place::OutOfReach => out_of_reach.push(path.clone()),
                Place::OwesNothing => {}
            }
        }
        for path in &recorded.boards {
            match self.board_place(path, group, undo, recorded) {
                Place::Moves => plan.boards.push(path.clone()),
                Place::Blocks => blocked.push(path.clone()),
                Place::OutOfReach => out_of_reach.push(path.clone()),
                Place::OwesNothing => {}
            }
        }
        if !blocked.is_empty() {
            return Err(MixedGroupRefusal::Blocked {
                noun: recorded.noun(),
                files: blocked,
            });
        }
        if !out_of_reach.is_empty() {
            let line = recorded.out_of_reach(undo, &out_of_reach);
            return Err(MixedGroupRefusal::OutOfReach(line));
        }
        if plan.sheets.is_empty() && plan.boards.is_empty() {
            return Err(MixedGroupRefusal::NothingToStep);
        }
        Ok(plan)
    }

    /// #4146: a member holds the group as one run of steps on top, all of
    /// which move; a later step between them blocks like one on top. A
    /// net-class pick on top blocks too, dead or not, unlike in a group of
    /// sheets alone.
    fn sheet_place(
        &self,
        path: &Path,
        group: UndoGroupId,
        undo: bool,
        recorded: &UndoGroupSheets,
    ) -> Place {
        let owed = undo || was_undone(recorded, path);
        let Some(engine) = self.engines.get(path) else {
            return Place::of(false, false, owed);
        };
        let split = undo && engine.undo_group_top_len(group) < engine.undo_group_len(group);
        let moves = direction(undo).top(engine) == Some(group) && !split;
        let blocks = if undo {
            engine.has_undo_group(group)
        } else {
            // A redo with no history at all: reopened, not edited.
            owed && (engine.can_undo() || engine.can_redo())
        };
        Place::of(moves, blocks, owed)
    }

    /// [`Self::sheet_place`] of the board at `path`.
    fn board_place(
        &self,
        path: &Path,
        group: UndoGroupId,
        undo: bool,
        recorded: &UndoGroupSheets,
    ) -> Place {
        let owed = undo || was_undone(recorded, path);
        let Some(engine) = self.board_engine(path) else {
            return Place::of(false, false, owed);
        };
        let split = undo && engine.undo_group_top_len(group) < engine.undo_group_len(group);
        let (top, blocks) = if undo {
            (engine.next_undo_group(), engine.has_undo_group(group))
        } else {
            (engine.next_redo_group(), owed)
        };
        Place::of(top == Some(group) && !split, blocks, owed)
    }

    /// Step the `sheets` of a plan; the patch of `in_view`, the sheet the
    /// caller names as the one in view, comes back apart. A parked one back
    /// at its file keeps its engine, unlike in a group of sheets alone.
    pub(crate) fn step_mixed_sheets(
        &mut self,
        in_view: Option<&Path>,
        sheets: &[PathBuf],
        group: UndoGroupId,
        undo: bool,
    ) -> MixedSheetSteps {
        let mut steps = MixedSheetSteps::default();
        for path in sheets {
            let Some(engine) = self.engines.get_mut(path) else {
                continue;
            };
            match step_sheet_run(engine, group, direction(undo)) {
                Ok(Some(patch)) => {
                    steps.moved.push(path.clone());
                    if in_view == Some(path.as_path()) {
                        steps.active = Some(patch);
                    } else {
                        self.sync_history_dirty(path);
                        steps.members.push((path.clone(), patch));
                    }
                }
                Ok(None) => {}
                Err(error) => steps.errors.push(error),
            }
        }
        steps
    }

    /// The sheets and boards of `moved` took the step: a redo of `group`
    /// owes exactly what an undo reverted.
    pub(crate) fn finish_mixed_group(
        &mut self,
        group: UndoGroupId,
        undo: bool,
        moved: Vec<PathBuf>,
    ) {
        if undo && let Some(record) = self.undo_groups.get_mut(&group) {
            record.undone = moved;
        }
        self.note_sheet_edit();
    }
}

fn direction(undo: bool) -> StepDirection {
    if undo {
        StepDirection::Undo
    } else {
        StepDirection::Redo
    }
}

fn was_undone(recorded: &UndoGroupSheets, path: &Path) -> bool {
    recorded.undone.iter().any(|undone| undone == path)
}
