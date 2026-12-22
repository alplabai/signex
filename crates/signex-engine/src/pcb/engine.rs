//! One board and its undo history: the only way an edit reaches a
//! [`PcbBoard`] (#661 slice 7, ADR-0005 addendum "Hosting board edits").
//!
//! The history holds the inverse commands of each step, never a board
//! snapshot, on [`History`] so undo depth, the cap and the save point behave
//! as they do for every other document.

use std::collections::{BTreeMap, HashSet};

use signex_history::{DEFAULT_UNDO_DEPTH, History};
use signex_types::pcb::PcbBoard;

use super::board_tools::restore_touched_rings;
use super::command::{BoardCommand, BoardPatch};
use super::error::BoardCommandError;
use crate::UndoGroupId;

/// A board, the history of the edits made to it and its revision.
#[derive(Debug)]
pub struct BoardEngine {
    board: PcbBoard,
    /// Each step is the commands that undo one edit, in the order they run.
    /// Undoing a step swaps it for the commands that redo it.
    pub(super) history: History<Vec<BoardCommand>>,
    /// Changes on every execute, undo and redo, and never repeats for one
    /// engine. Derived data (the ratsnest, the pick index) is keyed on it.
    revision: u64,
    /// Undo labels by timeline position (`History::position`), for steps
    /// made with [`Self::execute_labelled`].
    pub(super) labels: BTreeMap<usize, String>,
    /// Undo groups by timeline position, for steps made with
    /// [`Self::execute_grouped`]: undone and redone with the sheet steps of
    /// the same group (#2366).
    pub(super) groups: BTreeMap<usize, UndoGroupId>,
    /// Who made each step and what it touched, by timeline position (#3067,
    /// `pcb/provenance.rs`): one row per command, several for a step that
    /// commands joining its group folded into (#4166), oldest first.
    pub(super) stamps: BTreeMap<usize, Vec<super::provenance::BoardStepStamp>>,
    /// Groups the undo depth took older steps of while it kept newer ones
    /// (#4166, `pcb/fold.rs`): such a group cannot go back whole.
    pub(super) trimmed: HashSet<UndoGroupId>,
    /// The undo depth while a command joining a group runs (#4166): the
    /// history keeps every step until they fold, then goes back to it.
    pub(super) held_depth: Option<usize>,
    /// Test seam (#4170): set by [`Self::fail_next_rollback`].
    #[cfg(any(test, feature = "test-support"))]
    rollback_fault: bool,
}

impl BoardEngine {
    /// A board read from disk: the empty history is the saved state.
    /// `first_revision` must be above every revision an earlier engine for
    /// the same file reached, so a stale save completion cannot match.
    pub fn new(board: PcbBoard, first_revision: u64) -> Self {
        Self::with_history(board, first_revision, History::at_start(DEFAULT_UNDO_DEPTH))
    }

    /// A board not known to equal its file (a recovery copy): dirty until
    /// the next save.
    pub fn unsaved(board: PcbBoard, first_revision: u64) -> Self {
        Self::with_history(board, first_revision, History::unknown(DEFAULT_UNDO_DEPTH))
    }

    fn with_history(board: PcbBoard, revision: u64, history: History<Vec<BoardCommand>>) -> Self {
        Self {
            board,
            history,
            revision,
            labels: BTreeMap::new(),
            groups: BTreeMap::new(),
            stamps: BTreeMap::new(),
            trimmed: HashSet::new(),
            held_depth: None,
            #[cfg(any(test, feature = "test-support"))]
            rollback_fault: false,
        }
    }

    pub fn board(&self) -> &PcbBoard {
        &self.board
    }

    pub fn into_board(self) -> PcbBoard {
        self.board
    }

    /// Give the board a new id of its own (#2172): the repair of a missing or
    /// repeated one. Not an edit: no history step and no revision, so it is
    /// never dirty by itself and the next save writes it.
    pub fn reassign_document_id(&mut self, id: uuid::Uuid) {
        self.board.uuid = id;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Apply one command as one undo step. On a refusal the board, the
    /// history and the revision are unchanged. On
    /// [`BoardCommandError::RollbackFailed`] the board may be part-edited,
    /// no step is recorded, the revision moved and the save point is
    /// forgotten, so the board reads unsaved (#4170).
    pub fn execute(&mut self, command: BoardCommand) -> Result<BoardPatch, BoardCommandError> {
        let mut patches = self.execute_batch(vec![command])?;
        Ok(patches.remove(0))
    }

    /// Apply the commands in order as ONE undo step, all or nothing. An
    /// empty list changes nothing: no step, no new revision.
    pub fn execute_batch(
        &mut self,
        commands: Vec<BoardCommand>,
    ) -> Result<Vec<BoardPatch>, BoardCommandError> {
        if commands.is_empty() {
            return Ok(Vec::new());
        }
        self.check_lease(&commands)?;
        // #2507, #2906: a dimension follows what it measures in this step;
        // one that follows an object's move needs where it was before.
        // #3499: a removed via or pad ring that copper of its net now
        // touches comes back in this step.
        // #3915: a whole board put back is a state the history held, as it
        // was; nothing follows it.
        let whole = (commands.iter()).any(|c| matches!(c, BoardCommand::ReplaceBoard { .. }));
        let marks = super::dimension_follow::follow_marks(&self.board);
        let outcome = apply_all(&mut self.board, commands).and_then(|(inverses, patches)| {
            if whole {
                return Ok((inverses, patches));
            }
            super::dimension_refit::refit_after(&mut self.board, &marks, inverses, patches)
                .and_then(|(inverses, patches)| {
                    restore_touched_rings(&mut self.board, inverses, patches)
                })
        });
        #[cfg(any(test, feature = "test-support"))]
        let outcome = outcome.and_then(|run| self.take_rollback_fault().map(|()| run));
        let (inverses, patches) = outcome.inspect_err(|error| self.note_failure(error))?;
        // A new edit cuts the redo branch, labels and all.
        let applied = self.history.position();
        self.labels.retain(|at, _| *at <= applied);
        self.groups.retain(|at, _| *at <= applied);
        self.stamps.retain(|at, _| *at <= applied);
        self.history.record(undo_step(inverses));
        self.revision += 1;
        self.stamp_recorded(&patches);
        self.prune_labels();
        Ok(patches)
    }

    /// [`Self::execute_batch`] for an agent: refused, with nothing applied,
    /// when the board moved past `expected_revision`; the step carries
    /// `label` as its undo label.
    pub fn execute_labelled(
        &mut self,
        commands: Vec<BoardCommand>,
        label: &str,
        expected_revision: u64,
    ) -> Result<Vec<BoardPatch>, BoardCommandError> {
        if self.revision != expected_revision {
            return Err(BoardCommandError::StaleRevision {
                expected: expected_revision,
                current: self.revision,
            });
        }
        let made_step = !commands.is_empty();
        let patches = self.execute_batch(commands)?;
        if made_step {
            self.labels
                .insert(self.history.position(), label.to_string());
        }
        Ok(patches)
    }

    /// [`Self::execute_labelled`] stamped with `group`, so the app undoes and
    /// redoes it together with the sheet steps of that group (#2366).
    pub fn execute_grouped(
        &mut self,
        commands: Vec<BoardCommand>,
        label: &str,
        expected_revision: u64,
        group: UndoGroupId,
    ) -> Result<Vec<BoardPatch>, BoardCommandError> {
        let made_step = !commands.is_empty();
        let patches = self.execute_labelled(commands, label, expected_revision)?;
        if made_step {
            self.groups.insert(self.history.position(), group);
        }
        Ok(patches)
    }

    /// The group of the step Undo would take back, if it has one.
    pub fn next_undo_group(&self) -> Option<UndoGroupId> {
        self.groups.get(&self.history.position()).copied()
    }

    /// The group of the step Redo would apply, if it has one.
    pub fn next_redo_group(&self) -> Option<UndoGroupId> {
        self.groups.get(&(self.history.position() + 1)).copied()
    }

    /// Whether any step Undo can still reach carries `group`.
    pub fn has_undo_group(&self, group: UndoGroupId) -> bool {
        let position = self.history.position();
        self.groups
            .iter()
            .any(|(at, g)| *g == group && *at <= position)
    }

    /// How many steps of `group` sit on top of the undo stack one after
    /// another (#4146): one Undo of the group takes back all of them.
    pub fn undo_group_top_len(&self, group: UndoGroupId) -> usize {
        let position = self.history.position();
        let oldest = position.saturating_sub(self.history.undo_len());
        (oldest + 1..position + 1)
            .rev()
            .take_while(|at| self.groups.get(at) == Some(&group))
            .count()
    }

    /// How many steps Undo can reach carry `group` in all. More than
    /// [`Self::undo_group_top_len`] means a later step sits between them.
    pub fn undo_group_len(&self, group: UndoGroupId) -> usize {
        let position = self.history.position();
        (self.groups.iter())
            .filter(|(at, g)| **g == group && **at <= position)
            .count()
    }

    /// Undo the newest step when it carries `group`, and forget it: it does
    /// not land on the redo stack (a command client's revert, #4075; a grouped run
    /// that failed part-way, #4146). `None`, with nothing changed, when the
    /// newest step is not `group`'s.
    pub fn discard_undo_group_top(
        &mut self,
        group: UndoGroupId,
    ) -> Result<Option<Vec<BoardPatch>>, BoardCommandError> {
        if self.next_undo_group() != Some(group) {
            return Ok(None);
        }
        let Some(patches) = self.step(true)? else {
            return Ok(None);
        };
        self.history.discard_top();
        self.prune_labels();
        Ok(Some(patches))
    }

    /// Undo the newest steps recorded after `mark` that carry no undo
    /// group, newest first, and forget them: none lands on the redo stack (a
    /// command joining a group that did not land, #4166). Stops at a step
    /// recorded before `mark` or one with a group. How many were taken back;
    /// on an error the board and the history keep what was taken back.
    pub fn discard_plain_steps_after(
        &mut self,
        mark: crate::provenance::StepMark,
    ) -> Result<usize, BoardCommandError> {
        let mut taken = 0;
        while self.can_undo()
            && self.next_undo_group().is_none()
            && (self.stamps.get(&self.history.position()))
                .and_then(|rows| rows.last())
                .is_some_and(|step| step.is_after(mark))
        {
            if self.step(true)?.is_none() {
                break;
            }
            self.history.discard_top();
            self.prune_labels();
            taken += 1;
        }
        Ok(taken)
    }

    /// Whether any step Undo or Redo can still reach carries `group`: the
    /// group map holds only the steps the history holds.
    pub fn holds_group(&self, group: UndoGroupId) -> bool {
        self.groups.values().any(|g| *g == group)
    }

    /// Undo the newest step. `None` when there is nothing to undo. On a
    /// refusal the board and the history are unchanged; on
    /// [`BoardCommandError::RollbackFailed`] see [`Self::execute`]: the step
    /// stays where it was, but the board may be part-edited and reads
    /// unsaved (#4170).
    pub fn undo(&mut self) -> Result<Option<Vec<BoardPatch>>, BoardCommandError> {
        self.step(true)
    }

    /// Redo the newest undone step, see [`Self::undo`].
    pub fn redo(&mut self) -> Result<Option<Vec<BoardPatch>>, BoardCommandError> {
        self.step(false)
    }

    fn step(&mut self, undo: bool) -> Result<Option<Vec<BoardPatch>>, BoardCommandError> {
        let stack = if undo {
            self.history.undo_steps()
        } else {
            self.history.redo_steps()
        };
        let Some(step) = stack.last().cloned() else {
            return Ok(None);
        };
        self.check_lease(&step)?;
        let outcome = apply_all(&mut self.board, step);
        #[cfg(any(test, feature = "test-support"))]
        let outcome = outcome.and_then(|run| self.take_rollback_fault().map(|()| run));
        let (inverses, patches) = outcome.inspect_err(|error| self.note_failure(error))?;
        // An undo onto a full redo stack drops its far end.
        let far_end = (undo && self.history.redo_len() >= self.history.cap())
            .then(|| self.history.position() + self.history.redo_len());
        let far_group = far_end.and_then(|at| self.groups.get(&at).copied());
        self.history.begin_step(undo);
        self.history.finish_step(undo_step(inverses), undo);
        self.revision += 1;
        if !undo {
            self.stamp_redone();
        }
        self.prune_labels();
        self.note_trimmed(far_group);
        Ok(Some(patches))
    }

    /// A refusal leaves the board as it was. A failed rollback leaves it
    /// part-edited, which no revision, history step or save point describes:
    /// take a new revision so derived data is rebuilt, and forget the save
    /// point so the board reads unsaved.
    pub(super) fn note_failure(&mut self, error: &BoardCommandError) {
        if matches!(error, BoardCommandError::RollbackFailed(_)) {
            self.revision += 1;
            self.history.forget();
        }
    }

    /// Test seam (#4170): the next edit, undo or redo that applies runs,
    /// then reads as [`BoardCommandError::RollbackFailed`], leaving the board
    /// as the run left it, which no step describes. The only way to reach a
    /// failed rollback from outside the engine; product code never calls it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn fail_next_rollback(&mut self) {
        self.rollback_fault = true;
    }

    /// The fault [`Self::fail_next_rollback`] planted, once.
    #[cfg(any(test, feature = "test-support"))]
    fn take_rollback_fault(&mut self) -> Result<(), BoardCommandError> {
        if std::mem::take(&mut self.rollback_fault) {
            return Err(BoardCommandError::RollbackFailed(
                "a rollback fault planted by a test".to_string(),
            ));
        }
        Ok(())
    }

    /// The hook where the collab lease check goes (COLLABORATION_PLAN,
    /// v3.4): geometry-sensitive commands (`RouteTrace`, `ModifyZone`, ...)
    /// will need the advisory lease of their region, net or layer before
    /// they run. Every execute, undo and redo passes through here before it
    /// touches the board, so the API does not change when leases arrive.
    /// Today every command is allowed.
    pub(super) fn check_lease(&self, _commands: &[BoardCommand]) -> Result<(), BoardCommandError> {
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The history's timeline position (`History::position`).
    pub(super) fn position(&self) -> usize {
        self.history.position()
    }

    /// The commands of each undo step, oldest first.
    pub(super) fn undo_steps(&self) -> &[Vec<BoardCommand>] {
        self.history.undo_steps()
    }

    /// How many undo steps are held now.
    pub fn undo_len(&self) -> usize {
        self.history.undo_len()
    }

    /// How many undo steps the engine keeps at most.
    pub fn undo_depth(&self) -> usize {
        self.held_depth.unwrap_or_else(|| self.history.cap())
    }

    /// Keep `depth` steps from now on; lowering it drops the oldest at once
    /// (once a joining command's steps folded, #4166).
    pub fn set_undo_depth(&mut self, depth: usize) {
        if let Some(held) = self.held_depth.as_mut() {
            *held = depth.max(1);
            return;
        }
        self.set_history_cap(depth);
    }

    /// The history keeps `cap` steps: the far end of a redo stack longer
    /// than that goes too, and a group that keeps some steps is trimmed.
    pub(super) fn set_history_cap(&mut self, cap: usize) {
        let position = self.history.position();
        let keep = position + cap.max(1);
        let far: Vec<UndoGroupId> = (self.groups.range(keep + 1..))
            .map(|(_, group)| *group)
            .collect();
        self.history.set_cap(cap);
        self.prune_labels();
        self.note_trimmed(far);
    }

    /// The label of the step Undo would take back, if an agent made it.
    pub fn undo_label(&self) -> Option<&str> {
        self.labels
            .get(&self.history.position())
            .map(String::as_str)
    }

    /// The label of the step Redo would apply, if an agent made it.
    pub fn redo_label(&self) -> Option<&str> {
        self.labels
            .get(&(self.history.position() + 1))
            .map(String::as_str)
    }

    /// Does the board equal the last saved or loaded state, judged by the
    /// history alone? Undo back to the save point reads true again.
    pub fn is_at_save_point(&self) -> bool {
        !self.history.is_dirty()
    }

    /// The board on screen is what a save is writing.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// The file holds something no step reproduces: dirty until the next
    /// [`Self::mark_saved`].
    pub fn forget_save_point(&mut self) {
        self.history.forget();
    }

    /// Drop the labels of steps the history no longer holds (evicted by the
    /// cap, or cut with the redo branch). A group the cap took a step of
    /// while it keeps others is trimmed (#4166).
    pub(super) fn prune_labels(&mut self) {
        let position = self.history.position();
        let oldest = position.saturating_sub(self.history.undo_len());
        let newest = position + self.history.redo_len();
        self.labels.retain(|at, _| *at > oldest && *at <= newest);
        let mut evicted = Vec::new();
        self.groups.retain(|at, group| {
            if *at <= oldest {
                evicted.push(*group);
            }
            *at > oldest && *at <= newest
        });
        self.stamps.retain(|at, _| *at > oldest && *at <= newest);
        self.note_trimmed(evicted);
    }
}

/// Run `commands` on `board`, returning their inverses in the order the
/// commands ran. All or nothing: a refusal puts back what ran before it.
fn apply_all(
    board: &mut PcbBoard,
    commands: Vec<BoardCommand>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    let mut inverses = Vec::with_capacity(commands.len());
    let mut patches = Vec::with_capacity(commands.len());
    for command in commands {
        match command.apply(board) {
            Ok(applied) => {
                inverses.push(applied.inverse);
                patches.push(applied.patch);
            }
            Err(error) => {
                roll_back(board, inverses)?;
                return Err(error);
            }
        }
    }
    Ok((inverses, patches))
}

/// Put back what a refused run did: apply its `inverses`, last first. A
/// refused inverse leaves the board part-edited and reads as
/// [`BoardCommandError::RollbackFailed`].
pub(super) fn roll_back(
    board: &mut PcbBoard,
    inverses: Vec<BoardCommand>,
) -> Result<(), BoardCommandError> {
    for inverse in inverses.into_iter().rev() {
        inverse
            .apply(board)
            .map_err(|e| BoardCommandError::RollbackFailed(e.to_string()))?;
    }
    Ok(())
}

/// The step that undoes a run whose inverses are `inverses`: the same
/// commands, last first.
fn undo_step(mut inverses: Vec<BoardCommand>) -> Vec<BoardCommand> {
    inverses.reverse();
    inverses
}
