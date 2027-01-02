//! The undo and redo of a group that holds more than sheet steps (#2366), as
//! core operations of [`DocumentState`]: the plan, which writes nothing, then
//! the record. Each kind says where its members stand and steps them
//! (`document_kinds/group_steps.rs`); the sheets' step is here, the boards'
//! in the shell half, `app/undo_groups.rs`, whose module docs hold the rules.
//! A group of sheets alone is `state/sheet_change/group.rs`.

use std::path::{Path, PathBuf};

use signex_engine::{DocumentPatch, EngineError, UndoGroupId};
use signex_i18n_ids::Translatable;

use super::DocumentState;
use super::document_kinds::{GroupMove, GroupSteps, MemberPlace, group_steppers};
use super::step_lease::StepLease;
use crate::app::undo_groups::{StepDirection, step_sheet_run};

/// The members of a mixed group a step moves, all of them or none.
#[derive(Default)]
pub(crate) struct MixedGroupPlan {
    /// By kind, in the order they step.
    pub(crate) members: Vec<(&'static dyn GroupSteps, Vec<PathBuf>)>,
}

/// Why a mixed group does not step. Nothing moved.
#[derive(Debug)]
pub(crate) enum MixedGroupRefusal {
    /// The lease hook refused one of its documents (#3076).
    Held,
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

impl DocumentState {
    /// Which members of the group `step` moves, or why it moves none: a held
    /// document, a later step on any member, then a member out of reach.
    pub(crate) fn plan_mixed_group(
        &self,
        step: GroupMove,
        lease: StepLease,
    ) -> Result<MixedGroupPlan, MixedGroupRefusal> {
        if lease.is_held() {
            return Err(MixedGroupRefusal::Held);
        }
        let Some(recorded) = self.undo_groups.get(&step.group) else {
            return Err(MixedGroupRefusal::NothingToStep);
        };
        let mut plan = MixedGroupPlan::default();
        let (mut blocked, mut out_of_reach) = (Vec::new(), Vec::new());
        for stepper in group_steppers() {
            let mut moves = Vec::new();
            for path in stepper.members(recorded) {
                let owed = step.undo || recorded.undone.contains(path);
                match stepper.place(self, path, step, owed) {
                    MemberPlace::Moves => moves.push(path.clone()),
                    MemberPlace::Blocks => blocked.push(path.clone()),
                    MemberPlace::OutOfReach => out_of_reach.push(path.clone()),
                    MemberPlace::OwesNothing => {}
                }
            }
            plan.members.push((stepper, moves));
        }
        if !blocked.is_empty() {
            return Err(MixedGroupRefusal::Blocked {
                noun: recorded.noun(),
                files: blocked,
            });
        }
        if !out_of_reach.is_empty() {
            let line = recorded.out_of_reach(step.undo, &out_of_reach);
            return Err(MixedGroupRefusal::OutOfReach(line));
        }
        if plan.members.iter().all(|(_, moves)| moves.is_empty()) {
            return Err(MixedGroupRefusal::NothingToStep);
        }
        Ok(plan)
    }

    /// #4146: a member holds the group as one run of steps on top, all of
    /// which move; a later step between them blocks like one on top. A
    /// net-class pick on top blocks too, dead or not, unlike in a group of
    /// sheets alone.
    pub(crate) fn sheet_place(&self, path: &Path, step: GroupMove, owed: bool) -> MemberPlace {
        let GroupMove { group, undo } = step;
        let Some(engine) = self.engines.get(path) else {
            return MemberPlace::of(false, false, owed);
        };
        let split = undo && engine.undo_group_top_len(group) < engine.undo_group_len(group);
        let moves = direction(undo).top(engine) == Some(group) && !split;
        let blocks = if undo {
            engine.has_undo_group(group)
        } else {
            // A redo with no history at all: reopened, not edited.
            owed && (engine.can_undo() || engine.can_redo())
        };
        MemberPlace::of(moves, blocks, owed)
    }

    /// [`Self::sheet_place`] of the board at `path`.
    pub(crate) fn board_place(&self, path: &Path, step: GroupMove, owed: bool) -> MemberPlace {
        let GroupMove { group, undo } = step;
        let Some(engine) = self.board_engine(path) else {
            return MemberPlace::of(false, false, owed);
        };
        let split = undo && engine.undo_group_top_len(group) < engine.undo_group_len(group);
        let (top, blocks) = if undo {
            (engine.next_undo_group(), engine.has_undo_group(group))
        } else {
            (engine.next_redo_group(), owed)
        };
        MemberPlace::of(top == Some(group) && !split, blocks, owed)
    }

    /// Step the `sheets` of a plan; the patch of `in_view`, the sheet the
    /// caller names as the one in view, comes back apart. A parked one back
    /// at its file keeps its engine, unlike in a group of sheets alone.
    pub(crate) fn step_mixed_sheets(
        &mut self,
        in_view: Option<&Path>,
        sheets: &[PathBuf],
        step: GroupMove,
    ) -> MixedSheetSteps {
        let mut steps = MixedSheetSteps::default();
        for path in sheets {
            let Some(engine) = self.engines.get_mut(path) else {
                continue;
            };
            match step_sheet_run(engine, step.group, direction(step.undo)) {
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

    /// The members of `moved` took the step: a redo of `group` owes exactly
    /// what an undo reverted.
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
