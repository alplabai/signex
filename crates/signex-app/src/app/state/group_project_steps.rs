//! The project steps of an undo group, moved (#4078): a project's net-class
//! step and the pick marker of a sheet that names it, for the person's Undo
//! and Redo of the group (`app/undo_group_projects.rs`) and for `revert`
//! (`agent_edits/revert_projects.rs`), which takes them back as if they
//! never happened. Core writes, so the app side asks these and refreshes
//! its views.

use std::path::Path;

use signex_engine::UndoGroupId;
use signex_types::net_class::NetClass;

use super::rules_history::RuleState;
use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Undo (`undo`) or redo project `id`'s next net-class step: the table
    /// before it, when it moved.
    pub(crate) fn move_class_step(&mut self, id: ProjectId, undo: bool) -> Option<Vec<NetClass>> {
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let history = self.net_class_history.get_mut(&id)?;
        let before = project.data.net_classes.clone();
        let moved = if undo {
            history.undo(&mut project.data.net_classes)
        } else {
            history.redo(&mut project.data.net_classes)
        };
        if !moved {
            return None;
        }
        self.sync_project_history_dirty(id, false);
        Some(before)
    }

    /// Take back every net-class step of `group` on top of project `id`'s
    /// history, with no redo left of them: the table before, when any went.
    pub(crate) fn take_back_class_group(
        &mut self,
        id: ProjectId,
        group: UndoGroupId,
    ) -> Option<Vec<NetClass>> {
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let history = self.net_class_history.get_mut(&id)?;
        let before = project.data.net_classes.clone();
        let mut moved = false;
        while history.next_undo_group() == Some(group)
            && history.take_back(&mut project.data.net_classes)
        {
            moved = true;
        }
        if !moved {
            return None;
        }
        self.sync_project_history_dirty(id, false);
        Some(before)
    }

    /// Take back project `id`'s newest rules step when it is `group`'s,
    /// made from `current`: the state to restore, with no redo left of it.
    pub(crate) fn take_back_rules_of_group(
        &mut self,
        id: ProjectId,
        group: UndoGroupId,
        current: RuleState,
    ) -> Option<RuleState> {
        let history = self.rules_history.get_mut(&id)?;
        if history.next_undo_group() != Some(group) {
            return None;
        }
        history.take_back(current)
    }

    /// Move the pick marker next on `sheet`'s timeline (`undo`, else redo)
    /// to the other side, as its class step moved with it.
    pub(crate) fn pass_class_pick_on(&mut self, sheet: &Path, undo: bool) {
        if let Some(engine) = self.engines.get_mut(sheet) {
            engine.pass_class_pick(undo);
        }
        // A pass can push the saved step off a full stack.
        self.sync_history_dirty(sheet);
    }

    /// Take the pick marker on top of `sheet`'s undo side off its timeline
    /// when it names project `project`'s class step in `steps`. Whether it
    /// went.
    pub(crate) fn discard_class_pick_on(
        &mut self,
        sheet: &Path,
        project: ProjectId,
        steps: &[signex_engine::NetClassStepId],
    ) -> bool {
        let Some(engine) = self.engines.get_mut(sheet) else {
            return false;
        };
        let top = engine.next_class_pick(true);
        let ours = top.is_some_and(|m| m.project == project.raw() && steps.contains(&m.step));
        if !ours || !engine.discard_class_pick() {
            return false;
        }
        self.sync_history_dirty(sheet);
        true
    }
}
