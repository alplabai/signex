//! The one undo timeline of a sheet: edits of the sheet, net colours and the
//! net-class picks made on it (#1220, #661). A pick changes the project's
//! class table, not the sheet, so it is a marker
//! ([`signex_engine::ClassPickMarker`]) on the sheet's history; the table is
//! stepped through the project's own class history when the marker comes up.
//!
//! An undo or a redo takes, in this order: a drawing value still being typed
//! ([`typed_value_was_the_step`]), a timing source being typed, which lands as
//! a step of its own first (#3522), the pick on top of the sheet's timeline,
//! else its newest edit.

use std::path::Path;

use signex_engine::ClassPickMarker;

use super::{DocumentState, ProjectId};

/// Whether ending the drawing value being typed was already all this step has
/// to do. A value that did not read put the sheet back (`went_back`), and that
/// is an undo. A redo goes on.
pub(crate) const fn typed_value_was_the_step(undoing: bool, went_back: bool) -> bool {
    undoing && went_back
}

impl DocumentState {
    /// Whether the sheet at `path` has a step Ctrl+Z (`undoing`) or Ctrl+Y
    /// would move: an edit, or a pick that is still its project's newest
    /// class edit. Dead markers on the way are stepped over.
    pub(crate) fn sheet_has_step(&self, path: &Path, undoing: bool) -> bool {
        let Some(engine) = self.engines.get(path) else {
            return false;
        };
        // A typed preview is the next undo, and it ends any redo branch.
        if engine.live_edit_drawing().is_some() {
            return undoing;
        }
        engine
            .steps_from_top(undoing)
            .any(|marker| marker.is_none_or(|m| self.net_class_pick_is_live(m, undoing)))
    }

    /// The project whose class table the next step of the sheet at `path`
    /// moves: that step is a live pick.
    pub(crate) fn project_of_next_pick(&self, path: &Path, undoing: bool) -> Option<ProjectId> {
        let marker = (self.engines.get(path)?).next_class_pick(undoing)?;
        if !self.net_class_pick_is_live(marker, undoing) {
            return None;
        }
        let project = (self.projects.iter()).find(|p| p.id.raw() == marker.project)?;
        Some(project.id)
    }

    /// Step the timeline of the sheet at `path` over the markers on top of
    /// it: apply the first live one, drop the dead ones on the way (their
    /// project history moved on, or the project closed). `true` when a pick
    /// was applied; `false` when an edit of the sheet, or nothing, is next.
    pub(crate) fn step_net_class_pick(&mut self, path: &Path, undoing: bool) -> bool {
        while let Some(marker) =
            (self.engines.get(path)).and_then(|engine| engine.next_class_pick(undoing))
        {
            let applied = self.net_class_pick_is_live(marker, undoing);
            if applied {
                self.apply_pick(marker, undoing);
            }
            if let Some(engine) = self.engines.get_mut(path) {
                // A marker not applied is dead for good (see the engine).
                if applied {
                    engine.pass_class_pick(undoing);
                } else {
                    engine.pass_dead_class_pick(undoing);
                }
            }
            // A pass can push the saved step off a full stack.
            self.sync_history_dirty(path);
            if applied {
                return true;
            }
        }
        false
    }

    /// Revert (`undoing`) or re-apply the class-table step `marker` names.
    /// Only for a live marker ([`Self::net_class_pick_is_live`]): its project
    /// is open and its history's next step is the one named.
    fn apply_pick(&mut self, marker: ClassPickMarker, undoing: bool) {
        let history = &mut self.net_class_history;
        let stepped: Vec<_> = self
            .projects
            .iter_mut()
            .filter(|p| p.id.raw() == marker.project)
            .map(|project| {
                let history = history.entry(project.id).or_default();
                let moved = if undoing {
                    history.undo(&mut project.data.net_classes)
                } else {
                    history.redo(&mut project.data.net_classes)
                };
                debug_assert!(moved, "a live marker names a step the history can take");
                project.id
            })
            .collect();
        for id in stepped {
            self.sync_project_history_dirty(id, false);
        }
    }

    /// Whether `marker` is still the step its project's class history would
    /// revert (`undoing`) or re-apply, in a project that is still open.
    pub(crate) fn net_class_pick_is_live(&self, marker: ClassPickMarker, undoing: bool) -> bool {
        let Some(project) = self.projects.iter().find(|p| p.id.raw() == marker.project) else {
            return false;
        };
        self.net_class_history
            .get(&project.id)
            .is_some_and(|history| {
                let top = if undoing {
                    history.top_undo_id()
                } else {
                    history.top_redo_id()
                };
                top == Some(marker.step)
            })
    }
}

#[cfg(test)]
#[path = "sheet_steps_tests.rs"]
mod tests;
