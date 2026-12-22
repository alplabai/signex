//! The undo group of a command's run in the net-class history (#4078): the
//! steps a run made here carry the group its sheet and board steps carry.
//! A step is a whole-table snapshot, so the steps of one group on top of
//! the undo stack fold into one without loss: the oldest step's table and
//! stamp, the newest step's id (the one a pick marker on the top names).

use super::{NetClassHistory, StepId};
use crate::UndoGroupId;
use crate::provenance::StepMark;

impl NetClassHistory {
    /// Put every step recorded after `mark` that has no undo group yet into
    /// `group`, on either stack, then fold the newest undo steps of `group`
    /// into one step. Returns how many steps took the group.
    pub fn group_steps_after(&mut self, mark: StepMark, group: UndoGroupId) -> usize {
        let mut took = 0;
        for step in self.history.states_mut() {
            if step.group.is_none() && step.stamp.is_after(mark) {
                step.group = Some(group);
                took += 1;
            }
        }
        if took > 0 {
            self.fold_group_top(group);
        }
        took
    }

    /// Make the steps of `group` on top of the undo stack one step. The
    /// table does not move.
    fn fold_group_top(&mut self, group: UndoGroupId) {
        let count = (self.history.undo_steps().iter().rev())
            .take_while(|step| step.group == Some(group))
            .count();
        self.history.merge_newest(count, |steps| {
            steps
                .into_iter()
                .reduce(|oldest, newer| super::Step {
                    id: newer.id,
                    ..oldest
                })
                .expect("merge_newest hands over two steps or more")
        });
    }

    /// Whether a step of `group` is on either stack.
    pub fn holds_group(&self, group: UndoGroupId) -> bool {
        (self.history.states()).any(|step| step.group == Some(group))
    }

    /// Whether a step of `group` is on the undo stack (`undo`), else on the
    /// redo stack (#4175).
    pub fn holds_group_on(&self, undo: bool, group: UndoGroupId) -> bool {
        let steps = if undo {
            self.history.undo_steps()
        } else {
            self.history.redo_steps()
        };
        steps.iter().any(|step| step.group == Some(group))
    }

    /// The group of the step an undo would revert.
    pub fn next_undo_group(&self) -> Option<UndoGroupId> {
        self.history.undo_steps().last().and_then(|step| step.group)
    }

    /// The group of the step a redo would re-apply.
    pub fn next_redo_group(&self) -> Option<UndoGroupId> {
        self.history.redo_steps().last().and_then(|step| step.group)
    }

    /// Take back the newest undo step as if it never happened: `classes`
    /// goes back to the table before it and no redo brings it back
    /// (`revert` of a command's group, #4078). `false` when there is
    /// nothing to undo.
    pub fn take_back(&mut self, classes: &mut Vec<signex_types::net_class::NetClass>) -> bool {
        if !self.undo(classes) {
            return false;
        }
        self.history.discard_top();
        true
    }

    /// The ids of the steps of `group`, on either stack: the steps a pick
    /// marker can name.
    pub fn group_step_ids(&self, group: UndoGroupId) -> Vec<StepId> {
        (self.history.states())
            .filter(|step| step.group == Some(group))
            .map(|step| step.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use signex_types::net_class::NetClass;

    use super::*;
    use crate::NetClassCommand;

    fn add(name: &str) -> NetClassCommand {
        NetClassCommand::Add {
            class: NetClass::named(name),
        }
    }

    fn names(classes: &[NetClass]) -> Vec<&str> {
        classes.iter().map(|c| c.name.as_str()).collect()
    }

    /// #4078: a run's step keeps its group through undo and redo, and the
    /// depth cap keeps it while the step is kept and drops it with the step.
    #[test]
    fn a_group_survives_undo_redo_and_the_depth_cap() {
        let (mut classes, mut history) = (Vec::new(), NetClassHistory::default());
        history.apply(&mut classes, add("Mine")).unwrap();
        let mark = crate::step_mark();
        history.apply(&mut classes, add("Run")).unwrap();
        let group = UndoGroupId::new(7);

        assert_eq!(history.group_steps_after(mark, group), 1, "the run's step");
        assert_eq!(history.next_undo_group(), Some(group));
        assert!(history.undo(&mut classes));
        assert_eq!(history.next_redo_group(), Some(group), "undone");
        assert_eq!(history.next_undo_group(), None, "the person's step");
        assert!(history.redo(&mut classes));
        assert_eq!(history.next_undo_group(), Some(group), "redone");

        history.set_undo_depth(1);
        assert_eq!(history.next_undo_group(), Some(group), "the kept step");
        history.apply(&mut classes, add("Later")).unwrap();
        assert!(!history.holds_group(group), "evicted whole with its step");
    }

    /// #4078: two steps of one group on top fold into one step that goes
    /// back to the table before the oldest, with the oldest's stamp and the
    /// newest's id; a step of the person's between keeps them apart.
    #[test]
    fn a_groups_steps_fold_into_one_keeping_the_oldest_before() {
        let (mut classes, mut history) = (Vec::new(), NetClassHistory::default());
        history.apply(&mut classes, add("Mine")).unwrap();
        let mark = crate::step_mark();
        history.apply(&mut classes, add("B")).unwrap();
        let oldest_stamp = history.history.undo_steps()[1].stamp.clone();
        history.apply(&mut classes, add("C")).unwrap();
        let newest_id = history.top_undo_id();
        let group = UndoGroupId::new(3);

        assert_eq!(history.group_steps_after(mark, group), 2);
        assert_eq!(history.history.undo_len(), 2, "one step for the group");
        assert_eq!(history.top_undo_id(), newest_id, "the newest step's id");
        assert_eq!(history.history.undo_steps()[1].stamp, oldest_stamp);
        assert_eq!(names(&classes), ["Mine", "B", "C"], "the table stays");
        assert!(history.undo(&mut classes));
        assert_eq!(names(&classes), ["Mine"], "back before the oldest");
        assert!(history.redo(&mut classes));
        assert_eq!(names(&classes), ["Mine", "B", "C"]);

        // A later step of the same group right on top joins it.
        let mark = crate::step_mark();
        history.apply(&mut classes, add("D")).unwrap();
        assert_eq!(history.group_steps_after(mark, group), 1);
        assert_eq!(history.history.undo_len(), 2, "folded into the group's");
        // One of the person's between: two steps of the group stay.
        history.apply(&mut classes, add("E")).unwrap();
        let mark = crate::step_mark();
        history.apply(&mut classes, add("F")).unwrap();
        assert_eq!(history.group_steps_after(mark, group), 1);
        assert_eq!(history.history.undo_len(), 4);
        assert_eq!(history.group_step_ids(group).len(), 2);
    }

    /// #4078 part (b): a take-back puts the table back before the group's
    /// step and leaves nothing to redo; the person's older step stays.
    /// Fails on the code before part (b): there is no take-back.
    #[test]
    fn a_take_back_leaves_no_redo() {
        let (mut classes, mut history) = (Vec::new(), NetClassHistory::default());
        history.apply(&mut classes, add("Mine")).unwrap();
        let mark = crate::step_mark();
        history.apply(&mut classes, add("Run")).unwrap();
        history.group_steps_after(mark, UndoGroupId::new(2));

        assert!(history.take_back(&mut classes));
        assert_eq!(names(&classes), ["Mine"]);
        assert!(!history.can_redo(), "nothing brings it back");
        assert!(!history.holds_group(UndoGroupId::new(2)));
        assert!(history.can_undo(), "the person's step stays");
    }

    /// #4078: a restart (the table was replaced) drops the group's steps.
    #[test]
    fn a_restart_drops_the_group() {
        let (mut classes, mut history) = (Vec::new(), NetClassHistory::default());
        let mark = crate::step_mark();
        history.apply(&mut classes, add("Run")).unwrap();
        let group = UndoGroupId::new(1);
        history.group_steps_after(mark, group);
        assert!(history.holds_group(group));

        history.restart();

        assert!(!history.holds_group(group));
        assert!(history.group_step_ids(group).is_empty());
    }
}
