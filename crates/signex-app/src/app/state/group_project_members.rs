//! The project histories of an undo group (#4078): a command's run gives
//! the steps it made in a project's net-class and rules histories its group
//! (one of its own when it stepped nothing else), and the group's record
//! names those projects and the sheets whose net-class pick marker names a
//! class step of it. Undo, Redo and `revert` move them with the group
//! (`app/undo_group_projects.rs`, `agent_edits/revert_projects.rs`), and
//! `group_documents` names the project file.

use signex_engine::{StepMark, UndoGroupId};

use super::{DocumentState, ProjectId};
use crate::app::core::undo_groups::{LeftInPlace, UndoGroupSheets};

impl DocumentState {
    /// Put the steps every project's net-class and rules history recorded
    /// after `mark` into `group`, one step per history (the histories fold
    /// them). Whether any step took it.
    pub(super) fn group_project_steps_after(&mut self, mark: StepMark, group: UndoGroupId) -> bool {
        let mut took = false;
        for history in self.net_class_history.values_mut() {
            took |= history.group_steps_after(mark, group) > 0;
        }
        for history in self.rules_history.values_mut() {
            took |= history.group_steps_after(mark, group) > 0;
        }
        took
    }

    /// Add to `record` each project whose net-class or rules history holds
    /// `group`, and each open sheet with a pick marker that names a class
    /// step of it.
    pub(super) fn note_project_members(&self, group: UndoGroupId, record: &mut UndoGroupSheets) {
        for (id, history) in &self.net_class_history {
            if history.holds_group(group) && !record.classes.contains(id) {
                record.classes.push(*id);
            }
        }
        for (id, history) in &self.rules_history {
            if history.holds_group(group) && !record.rules.contains(id) {
                record.rules.push(*id);
            }
        }
        record.classes.sort_by_key(|id| id.raw());
        record.rules.sort_by_key(|id| id.raw());
        for id in &record.classes {
            let Some(history) = self.net_class_history.get(id) else {
                continue;
            };
            let steps = history.group_step_ids(group);
            for (path, engine) in &self.engines {
                if engine.holds_class_pick(id.raw(), &steps) && !record.pick_sheets.contains(path) {
                    record.pick_sheets.push(path.clone());
                }
            }
        }
        record.pick_sheets.sort();
    }

    /// Keep with `group`'s record the `left_in_place` entries of `answer`,
    /// the answer of the run that landed in it, each once.
    pub(crate) fn note_left_in_place(&mut self, group: UndoGroupId, answer: &serde_json::Value) {
        let Some(entries) = answer.get("left_in_place").cloned() else {
            return;
        };
        let Ok(entries) = serde_json::from_value::<Vec<LeftInPlace>>(entries) else {
            return;
        };
        let Some(record) = self.undo_groups.get_mut(&group) else {
            return;
        };
        for entry in entries {
            if !record.left_in_place.contains(&entry) {
                record.left_in_place.push(entry);
            }
        }
    }

    /// Whether a project's net-class or rules history holds `group`, on its
    /// undo or redo side.
    pub(crate) fn project_history_holds(&self, group: UndoGroupId) -> bool {
        (self.net_class_history.values()).any(|history| history.holds_group(group))
            || (self.rules_history.values()).any(|history| history.holds_group(group))
    }

    /// Project `project`'s histories were dropped or restarted (the project
    /// closed, or its data was replaced): no group's record names it any
    /// more. A record that named only project histories, the last of them
    /// this one, goes.
    pub(crate) fn forget_project_group_members(&mut self, project: ProjectId) {
        let mut emptied = Vec::new();
        for (group, record) in &mut self.undo_groups {
            if !record.classes.contains(&project) && !record.rules.contains(&project) {
                continue;
            }
            record.classes.retain(|id| *id != project);
            record.rules.retain(|id| *id != project);
            if record.classes.is_empty() {
                record.pick_sheets.clear();
            }
            if !record.has_members() {
                emptied.push(*group);
            }
        }
        for group in emptied {
            self.undo_groups.remove(&group);
        }
    }

    /// Drop from every record the projects whose history no longer holds
    /// its group (the depth cap took the step, or the history restarted).
    pub(super) fn forget_unheld_project_members(&mut self) {
        let (classes, rules) = (&self.net_class_history, &self.rules_history);
        for (group, record) in &mut self.undo_groups {
            let group = *group;
            let class_holds =
                |id: &ProjectId| (classes.get(id)).is_some_and(|h| h.holds_group(group));
            let rules_hold = |id: &ProjectId| (rules.get(id)).is_some_and(|h| h.holds_group(group));
            record.classes.retain(class_holds);
            record.rules.retain(rules_hold);
            if record.classes.is_empty() {
                record.pick_sheets.clear();
            }
        }
    }
}
