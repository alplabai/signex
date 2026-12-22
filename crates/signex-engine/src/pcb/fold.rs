//! A command joining an undo group costs no step of the undo depth (#4166):
//! once it landed, its steps fold into the newest step of the group it
//! joined. The undo depth is held open while it runs, so the steps it
//! records never push the person's older steps out. A group the depth took
//! older steps of while it kept newer ones is trimmed: it cannot go back
//! whole. The rules are in `docs/AGENT_EDITS.md`, "Joining an undo group".

use signex_history::MAX_UNDO_DEPTH;

use super::BoardEngine;
use crate::UndoGroupId;
use crate::provenance::StepMark;

/// Why a joining command's steps did not fold into its group. Nothing
/// changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FoldRefusal {
    /// The board has a step to redo: the fold would cut it.
    #[error("the board has a step the person can redo")]
    RedoPending,
    /// The newest step under the command's steps is not the group's.
    #[error("the group's step is not right under the command's steps")]
    GroupNotUnder,
}

impl BoardEngine {
    /// Keep every step from now on until [`Self::release_join_depth`]: a
    /// command joining a group runs, and its steps must not push the
    /// person's older steps out before they fold.
    pub fn hold_depth_for_join(&mut self) {
        if self.held_depth.is_some() {
            return;
        }
        let cap = self.history.cap();
        self.held_depth = Some(cap);
        self.history.set_cap(cap.saturating_add(MAX_UNDO_DEPTH));
    }

    /// Whether the depth is held for a joining command.
    pub fn holds_join_depth(&self) -> bool {
        self.held_depth.is_some()
    }

    /// The undo depth as it was before [`Self::hold_depth_for_join`] (or as
    /// it was set meanwhile); steps past it go now.
    pub fn release_join_depth(&mut self) {
        if let Some(cap) = self.held_depth.take() {
            self.set_history_cap(cap);
        }
    }

    /// Fold the plain steps on top of the undo stack recorded after `mark`
    /// (a joining command's) into the step under them, the newest of
    /// `group`: one step, whose undo runs the command's reverse commands
    /// first, then the group's. The step keeps the group's label; each
    /// command keeps its own row (`pcb/provenance.rs`). The board and its
    /// revision do not move; a save point on a state between the folded
    /// steps is forgotten. How many steps folded; `Ok(0)` when the command
    /// recorded none. Refused, with nothing changed, when there is a step to
    /// redo or the group's step is not right under them
    /// ([`Self::check_fold_into_group`]).
    pub fn fold_steps_into_group(
        &mut self,
        mark: StepMark,
        group: UndoGroupId,
    ) -> Result<usize, FoldRefusal> {
        let fresh = self.check_fold_into_group(mark, group)?;
        if fresh == 0 {
            return Ok(0);
        }
        let position = self.history.position();
        let target = position - fresh;
        // Oldest first in, newest first out: the last command is undone first.
        let merged = self.history.merge_newest(fresh + 1, |steps| {
            steps.into_iter().rev().flatten().collect()
        });
        debug_assert!(
            merged,
            "the stack holds the group's step and the fresh ones"
        );
        let step_label = self.labels.get(&target).cloned();
        let mut rows = self.stamps.remove(&target).unwrap_or_default();
        for row in &mut rows {
            row.keep_label(step_label.as_deref());
        }
        for at in target + 1..position + 1 {
            let label = self.labels.remove(&at);
            self.groups.remove(&at);
            for mut row in self.stamps.remove(&at).unwrap_or_default() {
                row.keep_label(label.as_deref());
                rows.push(row);
            }
        }
        self.stamps.insert(target, rows);
        self.prune_labels();
        Ok(fresh)
    }

    /// Whether [`Self::fold_steps_into_group`] would fold, without changing
    /// anything: how many steps it would fold (`Ok(0)` when the command
    /// recorded none), or why it would refuse. A run that left steps on
    /// several boards checks every board before it folds any (#4166).
    pub fn check_fold_into_group(
        &self,
        mark: StepMark,
        group: UndoGroupId,
    ) -> Result<usize, FoldRefusal> {
        let position = self.history.position();
        let oldest = position.saturating_sub(self.history.undo_len());
        let fresh = (oldest + 1..position + 1)
            .rev()
            .take_while(|at| {
                !self.groups.contains_key(at)
                    && (self.stamps.get(at))
                        .and_then(|rows| rows.last())
                        .is_some_and(|row| row.is_after(mark))
            })
            .count();
        if fresh == 0 {
            return Ok(0);
        }
        if self.history.can_redo() {
            return Err(FoldRefusal::RedoPending);
        }
        let target = position - fresh;
        if target <= oldest || self.groups.get(&target) != Some(&group) {
            return Err(FoldRefusal::GroupNotUnder);
        }
        Ok(fresh)
    }

    /// Whether the undo depth took older steps of `group` while the history
    /// still holds newer ones: it cannot go back whole.
    pub fn is_group_trimmed(&self, group: UndoGroupId) -> bool {
        self.trimmed.contains(&group) && self.holds_group(group)
    }

    /// `dropped`, the groups of steps the history just let go, are trimmed
    /// where the history still holds a step of them. A group it holds no
    /// step of any more is no longer listed.
    pub(super) fn note_trimmed(&mut self, dropped: impl IntoIterator<Item = UndoGroupId>) {
        for group in dropped {
            if self.holds_group(group) {
                self.trimmed.insert(group);
            }
        }
        let groups = &self.groups;
        self.trimmed
            .retain(|group| groups.values().any(|held| held == group));
    }
}

#[cfg(test)]
#[path = "fold_tests.rs"]
mod tests;
