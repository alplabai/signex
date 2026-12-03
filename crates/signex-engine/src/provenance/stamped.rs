//! What every stamped history does with its steps' stamps: stamp the steps a
//! request made, carry a stamp across an undo or a redo, list the applied
//! steps, and name the objects a step touched.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use signex_history::History;

use super::{AppliedStep, ObjectChanges, ObjectRef, StepMark, StepProvenance, StepStamp};

/// A history step that carries a [`StepStamp`].
pub trait StampedStep {
    fn stamp(&self) -> &StepStamp;
    fn stamp_mut(&mut self) -> &mut StepStamp;
}

/// A state a history restores, with its stamp: the step of a history whose
/// state type has no room for one (a component row, a rule set).
#[derive(Debug, Clone)]
pub struct Stamped<S> {
    pub state: S,
    pub stamp: StepStamp,
}

impl<S> Stamped<S> {
    pub fn new(state: S, stamp: StepStamp) -> Self {
        Self { state, stamp }
    }

    /// A step over `state` recorded now ([`StepStamp::recorded_now`]).
    pub fn recorded_now(state: S) -> Self {
        Self::new(state, StepStamp::recorded_now())
    }
}

impl<S> StampedStep for Stamped<S> {
    fn stamp(&self) -> &StepStamp {
        &self.stamp
    }

    fn stamp_mut(&mut self) -> &mut StepStamp {
        &mut self.stamp
    }
}

impl StepStamp {
    /// The stamp the state an undo (`undo`) or a redo moves to the other
    /// stack carries: the step's own, re-dated from the revision source on a
    /// redo.
    pub fn carried_now(&self, undo: bool) -> Self {
        if undo {
            self.clone()
        } else {
            self.clone().reapplied_now()
        }
    }
}

/// Give `provenance` to every step of `history`, on either stack, recorded
/// after `mark` that has none yet. Returns how many took it.
pub fn stamp_history_after<S: StampedStep>(
    history: &mut History<S>,
    mark: StepMark,
    provenance: &Arc<StepProvenance>,
) -> usize {
    history
        .states_mut()
        .map(|step| step.stamp_mut().stamp_after(mark, provenance))
        .filter(|took| *took)
        .count()
}

/// The applied steps of `history` (its undo stack, oldest first) whose last
/// application left a revision after `since`. `changes(before, after)` names
/// what a step changed: `before` is the state it restores, `after` the next
/// step's, or `None` for the newest step, whose after is the document now.
pub fn applied_steps<S: StampedStep>(
    history: &History<S>,
    since: u64,
    changes: impl Fn(&S, Option<&S>) -> ObjectChanges,
) -> Vec<AppliedStep> {
    applied_steps_in(history.undo_steps(), since, changes)
}

/// [`applied_steps`] of an undo stack held as a plain list, oldest first
/// (a block diagram's).
pub fn applied_steps_in<S: StampedStep>(
    steps: &[S],
    since: u64,
    changes: impl Fn(&S, Option<&S>) -> ObjectChanges,
) -> Vec<AppliedStep> {
    steps
        .iter()
        .enumerate()
        .filter(|(_, step)| step.stamp().applied_at() > since)
        .map(|(at, step)| AppliedStep {
            revision: step.stamp().applied_at(),
            provenance: step.stamp().provenance(),
            changes: changes(step, steps.get(at + 1)),
        })
        .collect()
}

/// Add what differs between `before` and `after`, objects of `kind` known by
/// `key`, to `changes`: added and changed in `after`'s order, removed in
/// `before`'s.
pub fn diff_by_key<T: PartialEq, K: Eq + std::hash::Hash + ToString>(
    kind: &'static str,
    before: &[T],
    after: &[T],
    key: impl Fn(&T) -> K,
    changes: &mut ObjectChanges,
) {
    // A collection the step left alone is usually the same allocation.
    if std::ptr::eq(before, after) || before == after {
        return;
    }
    let old: HashMap<K, &T> = before.iter().map(|o| (key(o), o)).collect();
    let mut kept = HashSet::with_capacity(after.len());
    for object in after {
        let id = key(object);
        match old.get(&id) {
            None => changes.added.push(ObjectRef::new(kind, id.to_string())),
            Some(was) if *was != object => {
                changes.changed.push(ObjectRef::new(kind, id.to_string()));
            }
            Some(_) => {}
        }
        kept.insert(id);
    }
    for object in before {
        let id = key(object);
        if !kept.contains(&id) {
            changes.removed.push(ObjectRef::new(kind, id.to_string()));
        }
    }
}

/// The top-level fields that differ between two states of one record (a
/// component row, a rule set), each named `kind` with its stored name. A
/// state that does not serialize to an object names nothing.
pub fn field_changes<T: serde::Serialize>(
    kind: &'static str,
    before: &T,
    after: &T,
) -> ObjectChanges {
    let mut changes = ObjectChanges::default();
    let (Ok(serde_json::Value::Object(before)), Ok(serde_json::Value::Object(after))) =
        (serde_json::to_value(before), serde_json::to_value(after))
    else {
        return changes;
    };
    for (name, value) in &after {
        match before.get(name) {
            None => changes.added.push(ObjectRef::new(kind, name.clone())),
            Some(was) if was != value => changes.changed.push(ObjectRef::new(kind, name.clone())),
            Some(_) => {}
        }
    }
    for name in before.keys().filter(|name| !after.contains_key(*name)) {
        changes.removed.push(ObjectRef::new(kind, name.clone()));
    }
    changes
}
