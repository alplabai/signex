//! Who made each undo step and what it touched (#3067).
//!
//! A history step carries a [`StepStamp`]: when it was recorded, the revision
//! it left the document at, and the catalog command that made it. The stamp
//! travels with the step through undo and redo, so the steps a query lists
//! are always the applied ones, each with its own command. The rules are in
//! `docs/PROVENANCE.md`.

mod engine_steps;
mod revision_point;
mod sheet_changes;
mod stamped;

use std::sync::Arc;

pub use engine_steps::StepSheets;
pub use revision_point::{RevisionDropped, RevisionPoint, revision_point, revision_point_of};
pub(crate) use sheet_changes::{
    SheetCollections, kept_objects, order_around, same_objects, sheet_changes, take_back_objects,
    take_back_objects_at, without_objects,
};
pub use stamped::{
    Stamped, StampedStep, applied_steps, applied_steps_in, diff_by_key, field_changes,
    stamp_history_after,
};

/// Where the request that made a step came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepOrigin {
    /// A menu row, a key, the palette, a context menu or a canvas gesture.
    Window,
    /// A headless `signex-cli` run.
    Cli,
    /// A client of the agent socket, whatever name it gives itself (#3685).
    Socket,
}

impl StepOrigin {
    /// The origin as the query answer names it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Cli => "cli",
            Self::Socket => "socket",
        }
    }
}

/// The catalog command that made a step: its id, its operands as
/// `name`/`value` texts, where it came from, the name its client gave
/// (#3894), and the id of the admission rule the request went on by
/// (ADR-0008 D7: a person's Allow is kept here, not journaled).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepProvenance {
    pub command: String,
    pub operands: Vec<(String, String)>,
    pub origin: StepOrigin,
    /// The name an agent-socket client gave itself; `None` for the window, a
    /// headless run and a client that gave none. A label only: the origin
    /// decides (#3685).
    pub client: Option<String>,
    pub rule: &'static str,
}

/// A point in the order steps are recorded in: every step recorded after
/// [`step_mark`] was taken is newer than the mark. Taken before a request
/// runs, so the steps it made can be stamped once it returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct StepMark(u64);

/// A mark for "now": see [`StepMark`].
pub fn step_mark() -> StepMark {
    StepMark(crate::next_revision())
}

/// The newest value the revision source handed out: the revision a history
/// with no document revision of its own (an editor's, a row's, a project's
/// rules) answers with, so `since` it lists only later steps.
pub fn latest_revision() -> u64 {
    crate::newest_revision()
}

/// What one history step carries besides the state it restores: when it was
/// recorded, the revision it left the document at, and who made it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepStamp {
    /// When the step was recorded, from the revision source, so it orders
    /// against a [`StepMark`]. A redo keeps it.
    seq: u64,
    /// The revision the step left the document at, the last time it was
    /// applied (recorded or redone).
    applied_at: u64,
    provenance: Option<Arc<StepProvenance>>,
}

impl StepStamp {
    /// A step recorded now, leaving the document at `revision`.
    pub fn recorded(revision: u64) -> Self {
        Self::opened_at(step_mark(), revision)
    }

    /// A step that began at `opened` and is recorded now, leaving the
    /// document at `revision`: a preview landed as a step is the work of
    /// whoever opened it, not of the edit that landed it.
    pub fn opened_at(opened: StepMark, revision: u64) -> Self {
        Self {
            seq: opened.0,
            applied_at: revision,
            provenance: None,
        }
    }

    /// [`Self::recorded`] for a history with no document revision of its
    /// own: the step's revision comes from the revision source.
    pub fn recorded_now() -> Self {
        let seq = crate::next_revision();
        Self {
            seq,
            applied_at: seq,
            provenance: None,
        }
    }

    /// This stamp, applied again (a redo) at `revision`.
    pub fn reapplied(self, revision: u64) -> Self {
        Self {
            applied_at: revision,
            ..self
        }
    }

    /// [`Self::reapplied`] at a revision from the revision source.
    pub fn reapplied_now(self) -> Self {
        self.reapplied(crate::next_revision())
    }

    /// The step changed the document again without a new step (a typing run
    /// that continues it): it now leaves the document at `revision`.
    pub fn moved_to(&mut self, revision: u64) {
        self.applied_at = revision;
    }

    /// [`Self::moved_to`] a revision from the revision source.
    pub fn moved_now(&mut self) {
        self.moved_to(crate::next_revision());
    }

    /// The revision the step left the document at, the last time it was
    /// applied.
    pub fn applied_at(&self) -> u64 {
        self.applied_at
    }

    /// The command that made the step; `None` for a gesture or a panel edit.
    pub fn provenance(&self) -> Option<Arc<StepProvenance>> {
        self.provenance.clone()
    }

    /// Was the step recorded after `mark`?
    pub fn is_after(&self, mark: StepMark) -> bool {
        self.seq > mark.0
    }

    /// Give `provenance` to this step when it was recorded after `mark` and
    /// has none yet. `true` when it took it.
    pub fn stamp_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> bool {
        if !self.is_after(mark) || self.provenance.is_some() {
            return false;
        }
        self.provenance = Some(Arc::clone(provenance));
        true
    }
}

/// One object a step touched: its kind and its id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectRef {
    /// The kind, as the query answer names it (`wire`, `symbol`,
    /// `parameter`, ...).
    pub kind: &'static str,
    /// A sheet object's uuid; a project setting's name.
    pub id: String,
}

impl ObjectRef {
    pub fn new(kind: &'static str, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }
}

/// The objects one step added, changed and removed, each in document order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectChanges {
    pub added: Vec<ObjectRef>,
    pub changed: Vec<ObjectRef>,
    pub removed: Vec<ObjectRef>,
}

impl ObjectChanges {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }
}

/// One applied step, as the provenance query lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedStep {
    /// The revision the step left the document at.
    pub revision: u64,
    /// The command that made it; `None` for a step no catalog command made
    /// (a canvas gesture, a panel edit).
    pub provenance: Option<Arc<StepProvenance>>,
    pub changes: ObjectChanges,
}

#[cfg(test)]
mod tests;
