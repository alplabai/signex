//! A command joining an undo group costs no step of the undo depth (#4166):
//! the board's depth is held while it runs and its steps fold into the
//! group's newest step once it landed (`signex_engine::pcb::BoardEngine`'s
//! `fold_steps_into_group`). The app side, which decides when a run landed,
//! is `crate::app::command::request::undo_group`.

use std::path::{Path, PathBuf};

use signex_engine::pcb::FoldRefusal;
use signex_engine::{StepMark, UndoGroupId};

use super::DocumentState;

impl DocumentState {
    /// The board at `board` keeps every step a command joining a group
    /// records until [`Self::release_join_depths`].
    pub(crate) fn hold_join_depth(&mut self, board: &Path) {
        if let Some(engine) = self.board_engine_mut(board) {
            engine.hold_depth_for_join();
        }
    }

    /// Every board's undo depth as it was before a joining command ran.
    pub(crate) fn release_join_depths(&mut self) {
        let mut released = false;
        for engine in self.board_engines_mut() {
            if engine.holds_join_depth() {
                engine.release_join_depth();
                released = true;
            }
        }
        if !released {
            return;
        }
        // A step past the depth may have taken the save point with it.
        let open: Vec<PathBuf> = self.boards.keys().cloned().collect();
        for path in open {
            self.sync_history_dirty(&path);
        }
    }

    /// Which of `sheets` and `boards` hold `group` trimmed: the undo depth
    /// took older steps of it there, so an undo takes back only what is
    /// left.
    pub(crate) fn group_trimmed_on(
        &self,
        group: UndoGroupId,
        sheets: &[PathBuf],
        boards: &[PathBuf],
    ) -> Vec<PathBuf> {
        let on_sheet = |path: &&PathBuf| {
            (self.engines.get(*path)).is_some_and(|engine| engine.is_group_trimmed(group))
        };
        let on_board = |path: &&PathBuf| {
            (self.board_engine(path)).is_some_and(|engine| engine.is_group_trimmed(group))
        };
        (sheets.iter().filter(on_sheet))
            .chain(boards.iter().filter(on_board))
            .cloned()
            .collect()
    }

    /// Fold the plain steps recorded after `mark` on each board that holds
    /// `join` into the group's newest step there; a step the run left on any
    /// other sheet or board joins the group as a step of its own, as before
    /// (`fold_steps_into`). Whether any step joined. Every board is checked
    /// before any folds: when one refuses (the group's step is not right
    /// under the run's, or there is a step to redo), none folds and nothing
    /// changed, so the caller takes the whole run back.
    pub(crate) fn fold_joined_steps(
        &mut self,
        mark: StepMark,
        join: UndoGroupId,
    ) -> Result<bool, FoldRefusal> {
        let mut boards: Vec<PathBuf> = (self.boards.iter())
            .filter(|(_, engine)| engine.holds_group(join))
            .map(|(path, _)| path.clone())
            .collect();
        boards.sort();
        for path in &boards {
            if let Some(engine) = self.boards.get(path) {
                engine.check_fold_into_group(mark, join)?;
            }
        }
        let mut folded = false;
        for path in boards {
            let Some(engine) = self.boards.get_mut(&path) else {
                continue;
            };
            folded |= engine.fold_steps_into_group(mark, join)? > 0;
            self.sync_history_dirty(&path);
        }
        Ok(self.fold_steps_into(mark, join) || folded)
    }
}
