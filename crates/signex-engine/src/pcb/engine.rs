//! One board and its undo history: the only way an edit reaches a
//! [`PcbBoard`] (#661 slice 7, ADR-0005 addendum "Hosting board edits").
//!
//! The history holds the inverse commands of each step, never a board
//! snapshot, on [`History`] so undo depth, the cap and the save point behave
//! as they do for every other document.

use std::collections::BTreeMap;

use signex_history::{DEFAULT_UNDO_DEPTH, History};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::DrawnGlyphs;

use super::board_tools::restore_touched_rings;
use super::command::{BoardCommand, BoardPatch};
use super::coordinate_limit::{Outside, first_newly_outside, outside_limit, part_label};
use super::error::BoardCommandError;
use crate::UndoGroupId;

/// A board, the history of the edits made to it and its revision.
#[derive(Debug)]
pub struct BoardEngine {
    board: PcbBoard,
    /// Each step is the commands that undo one edit, in the order they run.
    /// Undoing a step swaps it for the commands that redo it.
    history: History<Vec<BoardCommand>>,
    /// Changes on every execute, undo and redo, and never repeats for one
    /// engine. Derived data (the ratsnest, the pick index) is keyed on it.
    revision: u64,
    /// The revision of the last change to what is saved: derived data
    /// (the strings' glyphs, #4383) moves `revision` but not this, so a
    /// save landing or an agent's revision check reads it.
    content_revision: u64,
    /// The revisions [`Self::raise_revision_to`] jumped over since the last
    /// content change, each `(below, above)` with both ends excluded: they
    /// may be another board's, so they never read as this content.
    skipped: Vec<(u64, u64)>,
    /// Undo labels by timeline position (`History::position`), for steps
    /// made with [`Self::execute_labelled`].
    labels: BTreeMap<usize, String>,
    /// Undo groups by timeline position, for steps made with
    /// [`Self::execute_grouped`]: undone and redone with the sheet steps of
    /// the same group (#2366).
    pub(super) groups: BTreeMap<usize, UndoGroupId>,
    /// Who made each step and what it touched, by timeline position (#3067,
    /// `pcb/provenance.rs`).
    pub(super) stamps: BTreeMap<usize, super::provenance::BoardStepStamp>,
    /// How far from the file's zero point, in mm per axis, an edit may
    /// leave a stored point (#4227); `None` checks nothing. The app sets
    /// it from the board's project before each edit.
    coordinate_limit_mm: Option<f64>,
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
            content_revision: revision,
            skipped: Vec::new(),
            labels: BTreeMap::new(),
            groups: BTreeMap::new(),
            stamps: BTreeMap::new(),
            coordinate_limit_mm: None,
        }
    }

    /// Set the board coordinate limit later edits are held to (#4227).
    /// Undo and redo are never refused by it, and nothing on the board is
    /// checked or changed now.
    pub fn set_coordinate_limit(&mut self, limit_mm: Option<f64>) {
        self.coordinate_limit_mm = limit_mm;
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

    /// The revision of the last change to what is saved; at or below
    /// [`Self::revision`], below it only while derived data moved since.
    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    /// Whether nothing that is saved changed since the board was at
    /// `revision`: it is the current one, or only derived data moved since.
    pub fn is_content_at(&self, revision: u64) -> bool {
        (self.content_revision..=self.revision).contains(&revision)
            && !(self.skipped.iter()).any(|&(below, above)| below < revision && revision < above)
    }

    /// A change to what is saved: a new revision for both counters.
    fn bump_content(&mut self) {
        self.revision += 1;
        self.content_revision = self.revision;
        self.skipped.clear();
    }

    /// Apply one command as one undo step. On error the board, the history
    /// and the revision are unchanged.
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
        // #4540: a pour the edit reaches drops its source file's fill.
        let whole = (commands.iter()).any(|c| matches!(c, BoardCommand::ReplaceBoard { .. }));
        // #4227: what lies outside the limit before the step; a batch that is
        // only a whole board put back is a state the history held, and is
        // not held to it.
        let put_back = matches!(commands.as_slice(), [BoardCommand::ReplaceBoard { .. }]);
        let limit = self.coordinate_limit_mm.filter(|_| !put_back);
        let outside_before = limit.map(|mm| outside_limit(&self.board, mm));
        let marks = super::dimension_follow::follow_marks(&self.board);
        let before = (!whole)
            .then(|| super::source_fill::board_before(&self.board))
            .flatten();
        let (inverses, patches) = apply_all(&mut self.board, commands)
            .and_then(|(inverses, patches)| {
                if whole {
                    return Ok((inverses, patches));
                }
                super::dimension_refit::refit_after(&mut self.board, &marks, inverses, patches)
                    .and_then(|(inverses, patches)| {
                        restore_touched_rings(&mut self.board, inverses, patches)
                    })
                    .and_then(|(inverses, patches)| {
                        let before = before.as_ref();
                        super::source_fill::release_touched(
                            &mut self.board,
                            before,
                            inverses,
                            patches,
                        )
                    })
            })
            .and_then(|(inverses, patches)| match (limit, &outside_before) {
                (Some(limit_mm), Some(before)) => {
                    within_limit(&mut self.board, limit_mm, before, inverses, patches)
                }
                _ => Ok((inverses, patches)),
            })
            .inspect_err(|error| self.note_failure(error))?;
        // A new edit cuts the redo branch, labels and all.
        let applied = self.history.position();
        self.labels.retain(|at, _| *at <= applied);
        self.groups.retain(|at, _| *at <= applied);
        self.stamps.retain(|at, _| *at <= applied);
        self.history.record(undo_step(inverses));
        self.bump_content();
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
        // Derived data moved since is no change the agent missed.
        if !self.is_content_at(expected_revision) {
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

    /// Whether any step Undo or Redo can still reach carries `group`: the
    /// group map holds only the steps the history holds.
    pub fn holds_group(&self, group: UndoGroupId) -> bool {
        self.groups.values().any(|g| *g == group)
    }

    /// Undo the newest step. `None` when there is nothing to undo. On error
    /// the board and the history are unchanged.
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
        let (inverses, patches) =
            apply_all(&mut self.board, step).inspect_err(|error| self.note_failure(error))?;
        self.history.begin_step(undo);
        self.history.finish_step(undo_step(inverses), undo);
        self.bump_content();
        if !undo {
            self.stamp_redone();
        }
        self.prune_labels();
        Ok(Some(patches))
    }

    /// A refusal leaves the board as it was. A failed rollback leaves it
    /// part-edited, which no revision, history step or save point describes:
    /// take a new revision so derived data is rebuilt, and forget the save
    /// point so the board reads unsaved.
    pub(super) fn note_failure(&mut self, error: &BoardCommandError) {
        if matches!(error, BoardCommandError::RollbackFailed(_)) {
            self.bump_content();
            self.history.forget();
        }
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
        self.history.cap()
    }

    /// Keep `depth` steps from now on; lowering it drops the oldest at once.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.history.set_cap(depth);
        self.prune_labels();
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

    /// Set the derived glyphs of the board strings and footprint texts
    /// `glyphs` names (#4383, `BoardText::drawn_glyphs`,
    /// `PcbProperty::drawn_glyphs`). Not an edit: no history step and never
    /// dirty, since the glyphs are never saved. The revision moves when a
    /// string's glyphs changed, so what is worked out from the board (the
    /// pour fills, the check, the canvas) is worked out again; the content
    /// revision does not, so a save taken before still lands clean and an
    /// agent's revision still holds. Whether anything changed.
    pub fn set_drawn_glyphs(
        &mut self,
        glyphs: Vec<(pcb_geom::GlyphTarget, Option<std::sync::Arc<DrawnGlyphs>>)>,
    ) -> bool {
        let changed = pcb_geom::put_glyphs(&mut self.board, glyphs);
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// The board moved to another path (#4485): take `revision`, when it is
    /// above the current one, so nothing worked out for either path before
    /// the move reads as current. Not an edit: no history step, and the
    /// content revision stays, so a save taken before still lands clean.
    /// The revisions jumped over never read as this content.
    pub fn raise_revision_to(&mut self, revision: u64) {
        if revision > self.revision.saturating_add(1) {
            self.skipped.push((self.revision, revision));
        }
        self.revision = self.revision.max(revision);
    }

    /// Drop the labels of steps the history no longer holds (evicted by the
    /// cap, or cut with the redo branch).
    fn prune_labels(&mut self) {
        let position = self.history.position();
        let oldest = position.saturating_sub(self.history.undo_len());
        let newest = position + self.history.redo_len();
        self.labels.retain(|at, _| *at > oldest && *at <= newest);
        self.groups.retain(|at, _| *at > oldest && *at <= newest);
        self.stamps.retain(|at, _| *at > oldest && *at <= newest);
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

/// The run's result, or its refusal when it gave a part a point outside
/// `limit_mm` that the part did not have in `before` (#4227): the run is
/// then put back.
fn within_limit(
    board: &mut PcbBoard,
    limit_mm: f64,
    before: &Outside,
    inverses: Vec<BoardCommand>,
    patches: Vec<BoardPatch>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    let Some(part) = first_newly_outside(before, board, limit_mm) else {
        return Ok((inverses, patches));
    };
    // Named before the roll back, while a part the run added is there.
    let label = part_label(board, part);
    roll_back(board, inverses)?;
    Err(BoardCommandError::OutsideCoordinateLimit {
        part,
        label,
        limit_mm,
    })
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
