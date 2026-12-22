//! The only door to a board's contents after it opened (#661 slice 7).
//!
//! Every edit, undo and redo of a PCB passes through these three methods,
//! which run the board's `BoardEngine`, then keep the two things derived from
//! it in step in one place: the revision map (the ratsnest, the pick index
//! and a save completion key on it) and the dirty mark (clean again when the
//! history returns to its save point). Design: ADR-0005, "Hosting board
//! edits".

use std::path::{Path, PathBuf};

use signex_engine::pcb::{BoardCommand, BoardCommandError, BoardEngine, BoardPatch};

use super::DocumentState;

/// Why a board edit did not run. Nothing changed, except after
/// `Refused(BoardCommandError::RollbackFailed(_))`: the board may be
/// part-edited, its revision moved and its save point is forgotten, so it
/// reads unsaved (#4170).
#[derive(Debug, Clone, PartialEq)]
pub enum BoardEditError {
    NotLoaded(PathBuf),
    /// The tab is closed and its unsaved board is only kept for saving.
    Parked(PathBuf),
    /// The board opened read-only (a newer format) and is never written.
    ReadOnly(PathBuf),
    /// An installed extension's lease hook refused the edit (#3076): the
    /// line Messages shows, which names the file and the reason.
    Leased(String),
    Refused(BoardCommandError),
}

impl std::fmt::Display for BoardEditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLoaded(path) => write!(f, "no PCB is open at {}", path.display()),
            Self::Parked(path) => write!(
                f,
                "{} is closed with unsaved edits kept for saving; reopen it to edit or undo",
                path.display()
            ),
            Self::ReadOnly(path) => write!(
                f,
                "{} opened read-only (newer format); it cannot be edited",
                path.display()
            ),
            Self::Leased(line) => f.write_str(line),
            Self::Refused(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BoardEditError {}

impl From<BoardCommandError> for BoardEditError {
    fn from(error: BoardCommandError) -> Self {
        Self::Refused(error)
    }
}

/// A labelled edit checked against the revision its author read: an agent's
/// step, or an Update PCB change list built from one revision of the board.
#[derive(Debug, Clone, Copy)]
pub struct CheckedStep<'a> {
    pub label: &'a str,
    pub expected_revision: u64,
}

impl DocumentState {
    /// Run `commands` on the board at `path` as one undo step, all or
    /// nothing. With `checked`, the step is labelled and refused when the
    /// board moved past the revision it was built from.
    pub(crate) fn execute_board(
        &mut self,
        path: &Path,
        commands: Vec<BoardCommand>,
        checked: Option<CheckedStep<'_>>,
    ) -> Result<Vec<BoardPatch>, BoardEditError> {
        self.with_board_engine(path, |engine| match checked {
            Some(step) => engine.execute_labelled(commands, step.label, step.expected_revision),
            None => engine.execute_batch(commands),
        })
    }

    /// [`Self::execute_board`] with the step stamped with `group`, undone
    /// and redone with the sheet steps of that group (#2366).
    pub(crate) fn execute_board_grouped(
        &mut self,
        path: &Path,
        commands: Vec<BoardCommand>,
        step: CheckedStep<'_>,
        group: signex_engine::UndoGroupId,
    ) -> Result<Vec<BoardPatch>, BoardEditError> {
        self.with_board_engine(path, |engine| {
            engine.execute_grouped(commands, step.label, step.expected_revision, group)
        })
    }

    /// Undo the newest step of the board at `path`. `Ok(false)` when there is
    /// nothing to undo.
    pub(crate) fn undo_board(&mut self, path: &Path) -> Result<bool, BoardEditError> {
        self.step_board(path, true)
    }

    /// Redo the newest undone step of the board at `path`, see
    /// [`Self::undo_board`].
    pub(crate) fn redo_board(&mut self, path: &Path) -> Result<bool, BoardEditError> {
        self.step_board(path, false)
    }

    /// Take back the newest step of the board at `path` when it carries
    /// `group`, with nothing left to redo (#4075, #4146). `Ok(false)` when
    /// the newest step is not `group`'s.
    pub(crate) fn discard_board_group_top(
        &mut self,
        path: &Path,
        group: signex_engine::UndoGroupId,
    ) -> Result<bool, BoardEditError> {
        let taken = self.with_board_engine(path, |engine| engine.discard_undo_group_top(group))?;
        Ok(taken.is_some())
    }

    /// Take back the plain steps the board at `path` recorded after `mark`,
    /// with nothing left to redo (#4166). Whether any was taken back. A
    /// parked or read-only board took no step, so it is not refused here.
    /// On an error the board's revision and unsaved mark still follow what
    /// moved: the steps taken back before it, or a failed undo the engine
    /// could not put back (it moved the revision and forgot its save point).
    pub(crate) fn discard_board_steps_after(
        &mut self,
        path: &Path,
        mark: signex_engine::StepMark,
    ) -> Result<bool, BoardEditError> {
        let Some(engine) = self.board_engine_mut(path) else {
            return Ok(false);
        };
        let before = engine.revision();
        let taken = engine.discard_plain_steps_after(mark);
        self.board_moved_since(path, before);
        Ok(taken? > 0)
    }

    fn step_board(&mut self, path: &Path, undo: bool) -> Result<bool, BoardEditError> {
        let step = if undo {
            BoardEngine::undo
        } else {
            BoardEngine::redo
        };
        Ok(self.with_board_engine(path, step)?.is_some())
    }

    /// Run `f` on the engine of the editable board at `path`, then follow
    /// it (#4170): the revision map and the unsaved mark move whenever the
    /// engine's revision moved, on an error too. A rollback the engine could
    /// not finish moved it and forgot the save point, so the board reads
    /// unsaved; a refusal that put everything back moved nothing.
    fn with_board_engine<T>(
        &mut self,
        path: &Path,
        f: impl FnOnce(&mut BoardEngine) -> Result<T, BoardCommandError>,
    ) -> Result<T, BoardEditError> {
        let engine = self.editable_board(path)?;
        let before = engine.revision();
        let result = f(engine);
        self.board_moved_since(path, before);
        Ok(result?)
    }

    /// [`Self::board_history_moved`] when the engine at `path` is no longer
    /// at revision `before`.
    fn board_moved_since(&mut self, path: &Path, before: u64) {
        if (self.board_engine(path)).is_some_and(|engine| engine.revision() != before) {
            self.board_history_moved(path);
        }
    }

    fn editable_board(&mut self, path: &Path) -> Result<&mut BoardEngine, BoardEditError> {
        if !self.has_pcb_tab(path) && self.parked_pcb_boards.contains_key(path) {
            return Err(BoardEditError::Parked(path.to_path_buf()));
        }
        let engine = self
            .board_engine_mut(path)
            .ok_or_else(|| BoardEditError::NotLoaded(path.to_path_buf()))?;
        if engine.board().unknown.newer_minor_source.is_some() {
            return Err(BoardEditError::ReadOnly(path.to_path_buf()));
        }
        Ok(engine)
    }

    /// The engine at `path` executed, undid or redid a step.
    fn board_history_moved(&mut self, path: &Path) {
        let Some(revision) = self.board_engine(path).map(|e| e.revision()) else {
            return;
        };
        self.note_pcb_revision(path, revision);
        self.note_document_changed(path);
        self.sync_history_dirty(path);
    }

    /// `(can_undo, can_redo)` of the board at `path`; none for a parked one.
    /// The person's Update PCB group the board reaches counts (#4175).
    pub(crate) fn board_history_available(&self, path: &Path) -> (bool, bool) {
        if !self.has_pcb_tab(path) {
            return (false, false);
        }
        let (undo, redo) = self
            .board_engine(path)
            .map_or((false, false), |e| (e.can_undo(), e.can_redo()));
        (
            undo || self.board_reach_group(path, true).is_some(),
            redo || self.board_reach_group(path, false).is_some(),
        )
    }

    /// The person's Update PCB group (#4175) the Undo (`undo`), else Redo,
    /// of the board at `path` moves before the board's own next step: the
    /// newest one ran on this board still to undo (the oldest still to
    /// redo) in its project's net-class or rules history, when the board's
    /// own next step was recorded before it (after it, for a redo) or the
    /// board has none. Its board step, when it has one, moves with it. A
    /// board edit made after the group went back ends its Redo here.
    pub(crate) fn board_reach_group(
        &self,
        path: &Path,
        undo: bool,
    ) -> Option<signex_engine::UndoGroupId> {
        let (group, mark) = self.update_pcb_group_on(path, undo)?;
        let has_own = self
            .board_engine(path)
            .is_some_and(|e| if undo { e.can_undo() } else { e.can_redo() });
        let own_is_newer = self
            .board_engine(path)
            .is_some_and(|e| e.next_step_is_after(undo, mark));
        // Undo takes the newer of the two first, Redo the older.
        let first = !has_own || (own_is_newer != undo);
        first.then_some(group)
    }

    /// The person's Update PCB group ran on `board` whose project part is
    /// next to undo (newest) or to redo (oldest), with its mark.
    fn update_pcb_group_on(
        &self,
        board: &Path,
        undo: bool,
    ) -> Option<(signex_engine::UndoGroupId, signex_engine::StepMark)> {
        let held = |group: signex_engine::UndoGroupId,
                    record: &crate::app::core::undo_groups::UndoGroupSheets| {
            let classes = (record.classes.iter())
                .filter_map(|id| self.net_class_history.get(id))
                .any(|h| h.holds_group_on(undo, group));
            let rules = (record.rules.iter())
                .filter_map(|id| self.rules_history.get(id))
                .any(|h| h.holds_group_on(undo, group));
            classes || rules
        };
        let candidates = (self.undo_groups.iter()).filter_map(|(group, record)| {
            let reach = record.board_reach.as_ref()?;
            let reached = reach.board == board && (undo || !self.reach_ended(reach));
            (reached && held(*group, record)).then_some((*group, reach.mark))
        });
        if undo {
            candidates.max_by_key(|(_, mark)| *mark)
        } else {
            candidates.min_by_key(|(_, mark)| *mark)
        }
    }

    /// Whether the board had a new edit since `reach`'s group went back
    /// (#4175): its Redo no longer reaches the group, which the Net
    /// Classes panel and the Rules tab still redo.
    fn reach_ended(&self, reach: &crate::app::core::undo_groups::BoardReach) -> bool {
        let Some(undone_at) = reach.undone_at else {
            return false;
        };
        (self.board_engine(&reach.board)).is_some_and(|e| e.holds_step_recorded_after(undone_at))
    }
}
