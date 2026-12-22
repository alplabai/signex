//! Undo / redo of a project's stored rule set (#1085).
//!
//! The rule set is a few hundred bytes, so each step keeps the whole prior
//! [`RuleState`] rather than an inverse command: `rules: None` is "the
//! project stores no rules", which makes the store action undoable too.
//! The steps live in the shared snapshot [`History`] (depth capped).

use std::sync::Arc;

use signex_engine::{
    AppliedStep, ObjectChanges, ObjectRef, StampedStep, StepMark, StepProvenance, StepStamp,
    UndoGroupId,
};
use signex_history::History;

use crate::app::core::rule_state::RuleState;

/// Depth cap of the undo and redo stacks; a few hundred bytes a step.
const HISTORY_DEPTH: usize = signex_history::DEFAULT_UNDO_DEPTH;

/// One step of the rule history: the state it restores, its stamp (#3067)
/// and the undo group of the command's run it belongs to (#4078). The
/// stamp and the group travel with the step through undo and redo.
#[derive(Debug, Clone)]
struct RuleStep {
    state: RuleState,
    stamp: StepStamp,
    group: Option<UndoGroupId>,
}

impl StampedStep for RuleStep {
    fn stamp(&self) -> &StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut StepStamp {
        &mut self.stamp
    }
}

/// One project's rule-edit history.
///
/// Its save point is never read: the `.snxprj` is clean when it encodes to
/// the bytes on disk (`state/dirty/project_history.rs`), so no `is_dirty`
/// is exposed here.
#[derive(Debug)]
pub struct RulesHistory {
    steps: History<RuleStep>,
    /// Per undo step, oldest first: the project's General history position
    /// when the step was recorded, which orders the two histories.
    undo_marks: Vec<usize>,
    /// The same for the redo steps, the next redo last.
    redo_marks: Vec<usize>,
}

impl Default for RulesHistory {
    fn default() -> Self {
        Self {
            steps: History::at_start(HISTORY_DEPTH),
            undo_marks: Vec::new(),
            redo_marks: Vec::new(),
        }
    }
}

impl RulesHistory {
    /// Keep `depth` undo steps from now on; lowering it drops the oldest.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.steps.set_cap(depth);
        self.trim_marks();
    }

    /// How many undo steps are kept.
    pub fn undo_depth(&self) -> usize {
        self.steps.cap()
    }

    /// Remember `before` as the state to return to, made with the General
    /// history at `general_position`; a new edit drops redo.
    pub fn record_at(&mut self, before: impl Into<RuleState>, general_position: usize) {
        self.steps.record(RuleStep {
            state: before.into(),
            stamp: StepStamp::recorded_now(),
            group: None,
        });
        self.undo_marks.push(general_position);
        self.redo_marks.clear();
        self.trim_marks();
    }

    /// [`Self::record_at`] with the General history at its start.
    #[cfg(test)]
    pub fn record(&mut self, before: impl Into<RuleState>) {
        self.record_at(before, 0);
    }

    /// Step back from `current`; returns the state to restore.
    pub fn undo(&mut self, current: RuleState) -> Option<RuleState> {
        let restored = self.step(current, true)?;
        self.redo_marks.extend(self.undo_marks.pop());
        self.trim_marks();
        Some(restored)
    }

    /// Take back the newest step, made from `current`, as if it never
    /// happened: no redo brings it back. Returns the state to restore.
    pub fn take_back(&mut self, current: RuleState) -> Option<RuleState> {
        let restored = self.undo(current)?;
        self.steps.discard_top();
        self.redo_marks.pop();
        Some(restored)
    }

    /// Step forward from `current`; returns the state to restore.
    pub fn redo(&mut self, current: RuleState) -> Option<RuleState> {
        let restored = self.step(current, false)?;
        self.undo_marks.extend(self.redo_marks.pop());
        self.trim_marks();
        Some(restored)
    }

    pub fn can_undo(&self) -> bool {
        self.steps.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.steps.can_redo()
    }

    /// Whether this history's next step (`undo`, else redo) comes before the
    /// General history's, which stands at `general_position`.
    pub fn steps_before_general(&self, undo: bool, general_position: usize) -> bool {
        if undo {
            self.undo_marks
                .last()
                .is_some_and(|mark| *mark >= general_position)
        } else {
            self.redo_marks
                .last()
                .is_some_and(|mark| *mark <= general_position)
        }
    }

    /// Drop the marks of steps the depth cap evicted.
    fn trim_marks(&mut self) {
        let undo = self.undo_marks.len().saturating_sub(self.steps.undo_len());
        self.undo_marks.drain(..undo);
        let redo = self.redo_marks.len().saturating_sub(self.steps.redo_len());
        self.redo_marks.drain(..redo);
    }

    /// Move one step from `current`: the state to restore, `current` going
    /// to the other stack with the step's stamp (#3067).
    fn step(&mut self, current: RuleState, undo: bool) -> Option<RuleState> {
        let target = self.steps.begin_step(undo)?;
        let current = RuleStep {
            state: current,
            stamp: target.stamp.carried_now(undo),
            group: target.group,
        };
        self.steps.finish_step(current, undo);
        Some(target.state)
    }

    /// Put every step recorded after `mark` that has no undo group yet into
    /// `group`, on either stack, then fold the newest undo steps of `group`
    /// into one (#4078): a whole-state snapshot, it keeps the oldest step's
    /// state, stamp and General history mark. Returns how many took it.
    pub fn group_steps_after(&mut self, mark: StepMark, group: UndoGroupId) -> usize {
        let mut took = 0;
        for step in self.steps.states_mut() {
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

    /// Make the steps of `group` on top of the undo stack one step, and
    /// drop the marks of the newer ones. The rules do not move.
    fn fold_group_top(&mut self, group: UndoGroupId) {
        let count = (self.steps.undo_steps().iter().rev())
            .take_while(|step| step.group == Some(group))
            .count();
        let folded = self.steps.merge_newest(count, |steps| {
            (steps.into_iter().next()).expect("merge_newest hands over two steps or more")
        });
        if folded {
            let keep = self.undo_marks.len().saturating_sub(count - 1);
            self.undo_marks.truncate(keep);
        }
    }

    /// Whether a step of `group` is on either stack.
    pub fn holds_group(&self, group: UndoGroupId) -> bool {
        (self.steps.states()).any(|step| step.group == Some(group))
    }

    /// Whether a step of `group` is on the undo stack (`undo`), else on the
    /// redo stack (#4175).
    pub fn holds_group_on(&self, undo: bool, group: UndoGroupId) -> bool {
        let steps = if undo {
            self.steps.undo_steps()
        } else {
            self.steps.redo_steps()
        };
        steps.iter().any(|step| step.group == Some(group))
    }

    /// The group of the step an undo would revert: Undo and `revert` move
    /// a group's rules step with the rest of the group (#4078).
    pub fn next_undo_group(&self) -> Option<UndoGroupId> {
        self.steps.undo_steps().last().and_then(|step| step.group)
    }

    /// The group of the step a redo would re-apply.
    pub fn next_redo_group(&self) -> Option<UndoGroupId> {
        self.steps.redo_steps().last().and_then(|step| step.group)
    }

    /// Give `provenance` to every step recorded after `mark` that has none
    /// yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        signex_engine::stamp_history_after(&mut self.steps, mark, provenance)
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the rule sections it changed and the
    /// router tool as a `setting`. `now` is the project's rule state now.
    pub fn applied_steps_since(&self, now: &RuleState, since: u64) -> Vec<AppliedStep> {
        signex_engine::applied_steps(&self.steps, since, |step, next| {
            rule_changes(&step.state, next.map_or(now, |next| &next.state))
        })
    }

    #[cfg(test)]
    pub(crate) fn undo_len(&self) -> usize {
        self.steps.undo_len()
    }
}

/// What a rule step changed: each section of the rule set by its stored name
/// (`rule`), the rule set itself when it was stored or dropped, and the
/// router tool.
fn rule_changes(before: &RuleState, after: &RuleState) -> ObjectChanges {
    let mut changes = match (&before.rules, &after.rules) {
        (Some(before), Some(after)) => signex_engine::field_changes("rule", before, after),
        (None, Some(_)) => ObjectChanges {
            added: vec![ObjectRef::new("setting", "rules")],
            ..ObjectChanges::default()
        },
        (Some(_), None) => ObjectChanges {
            removed: vec![ObjectRef::new("setting", "rules")],
            ..ObjectChanges::default()
        },
        (None, None) => ObjectChanges::default(),
    };
    if before.router_tool_diameter != after.router_tool_diameter {
        changes
            .changed
            .push(ObjectRef::new("setting", "router_tool_diameter"));
    }
    changes
}

#[cfg(test)]
mod order_tests {
    use super::*;

    fn state() -> RuleState {
        RuleState {
            rules: None,
            router_tool_diameter: None,
        }
    }

    /// General step, rule step, General step: undo and redo walk them back
    /// and forth in the order they were made.
    #[test]
    fn a_rule_step_keeps_its_place_between_general_steps() {
        let mut history = RulesHistory::default();
        history.record_at(state(), 1);
        assert!(!history.steps_before_general(true, 2), "the later edit");
        assert!(history.steps_before_general(true, 1), "then the rule step");
        history.undo(state()).expect("a step");
        assert!(!history.steps_before_general(true, 1), "none left");
        assert!(
            !history.steps_before_general(false, 0),
            "General redo first"
        );
        assert!(history.steps_before_general(false, 1), "then the rule step");
        history.redo(state()).expect("a step");
        assert!(!history.steps_before_general(false, 1), "none left");
    }

    fn state_with_tool(diameter: f64) -> RuleState {
        RuleState {
            rules: None,
            router_tool_diameter: Some(diameter),
        }
    }

    /// Two steps, the newest taken back: the older one stays undoable at
    /// its own mark, nothing is left to redo, and no redo mark lingers.
    #[test]
    fn take_back_drops_the_newest_step_and_its_mark() {
        let mut history = RulesHistory::default();
        history.record_at(state_with_tool(1.0), 2);
        history.record_at(state_with_tool(2.0), 4);

        let restored = history.take_back(state_with_tool(3.0));

        assert_eq!(restored, Some(state_with_tool(2.0)), "the newest before");
        assert!(history.can_undo(), "the older step stays");
        assert!(!history.can_redo(), "the taken-back step cannot be redone");
        assert_eq!(history.undo_len(), 1);
        assert!(history.steps_before_general(true, 2), "older step's mark");
        assert!(!history.steps_before_general(true, 3), "newest mark gone");
        assert!(
            !history.steps_before_general(false, usize::MAX),
            "no redo mark left"
        );
        assert_eq!(
            history.undo(state_with_tool(2.0)),
            Some(state_with_tool(1.0))
        );
        assert!(!history.steps_before_general(true, 0), "marks now empty");
        assert!(history.steps_before_general(false, 2), "its redo mark");
    }

    /// #4078: a run's two rule steps fold into one group step that goes
    /// back to the state before the oldest and keeps the oldest's General
    /// mark; the group travels through undo and redo and leaves with the
    /// step the depth cap drops.
    #[test]
    fn a_rule_group_step_keeps_its_general_mark() {
        let mut history = RulesHistory::default();
        history.record_at(state_with_tool(1.0), 1);
        let mark = signex_engine::step_mark();
        history.record_at(state_with_tool(2.0), 3);
        history.record_at(state_with_tool(3.0), 4);
        let group = UndoGroupId::new(9);

        assert_eq!(history.group_steps_after(mark, group), 2);
        assert_eq!(history.undo_len(), 2, "one step for the group");
        assert_eq!(history.next_undo_group(), Some(group));
        assert!(history.steps_before_general(true, 3), "the oldest's mark");
        assert!(!history.steps_before_general(true, 4), "newer mark gone");
        assert_eq!(
            history.undo(state_with_tool(4.0)),
            Some(state_with_tool(2.0)),
            "back before the oldest step"
        );
        assert_eq!(history.next_redo_group(), Some(group), "undone");
        assert!(history.steps_before_general(false, 3), "its mark moved");
        assert_eq!(history.next_undo_group(), None, "the person's step");
        let redone = history.redo(state_with_tool(2.0));
        assert_eq!(redone, Some(state_with_tool(4.0)));
        assert_eq!(history.next_undo_group(), Some(group), "redone");

        history.set_undo_depth(1);
        assert_eq!(history.next_undo_group(), Some(group), "the kept step");
        history.record_at(state(), 5);
        assert!(!history.holds_group(group), "dropped whole with its step");
    }

    #[test]
    fn the_marks_follow_the_depth_cap() {
        let mut history = RulesHistory::default();
        history.record_at(state(), 0);
        history.record_at(state(), 5);
        history.set_undo_depth(1);
        history.undo(state()).expect("the newest step");
        assert!(history.undo(state()).is_none());
        assert!(!history.steps_before_general(true, 0), "its mark went too");
    }
}
