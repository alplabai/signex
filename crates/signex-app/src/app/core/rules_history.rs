//! Undo / redo of a project's stored rule set (#1085).
//!
//! The rule set is a few hundred bytes, so each step keeps the whole prior
//! [`RuleState`] rather than an inverse command: `rules: None` is "the
//! project stores no rules", which makes the store action undoable too.
//! The steps live in the shared snapshot [`History`] (depth capped).

use std::sync::Arc;

use signex_engine::{AppliedStep, ObjectChanges, ObjectRef, Stamped, StepMark, StepProvenance};
use signex_history::History;

use crate::app::core::rule_state::RuleState;

/// Depth cap of the undo and redo stacks; a few hundred bytes a step.
const HISTORY_DEPTH: usize = signex_history::DEFAULT_UNDO_DEPTH;

/// One project's rule-edit history.
///
/// Its save point is never read: the `.snxprj` is clean when it encodes to
/// the bytes on disk (`state/dirty/project_history.rs`), so no `is_dirty`
/// is exposed here.
#[derive(Debug)]
pub struct RulesHistory {
    steps: History<Stamped<RuleState>>,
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
        self.steps.record(Stamped::recorded_now(before.into()));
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
        let stamp = target.stamp.carried_now(undo);
        self.steps.finish_step(Stamped::new(current, stamp), undo);
        Some(target.state)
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
            router_tool_unread: None,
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
            router_tool_unread: None,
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
