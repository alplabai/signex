//! The lines waiting for their project's bind, as the journal gate knows
//! them (IO grant series S5a review): a quit that ends while one still
//! waits says it once as not written, and its later stamp or refusal says
//! nothing more. The holds those lines keep on the gate are counted apart,
//! so a quit that ran out of time with only a bind waiting does not say a
//! write was still running. See `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::append::Journal;
use crate::app::ProjectId;

#[derive(Default)]
pub(super) struct BindWaits {
    /// Each waiting line's journal, by its project instance and id.
    lines: Mutex<HashMap<(ProjectId, u64), Journal>>,
    /// How many of the gate's running are bind holds, not writes.
    holds: Mutex<usize>,
}

impl BindWaits {
    /// The line `id` of `project` waits for its bind.
    pub(super) fn wait(&self, project: ProjectId, id: u64, journal: Journal) {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        lines.insert((project, id), journal);
    }

    /// The waiting line `id` of `project` is taken to be stamped or
    /// refused: whether it is still its taker's to write or say (`false`:
    /// the quit already said it, and ended it).
    pub(super) fn take(&self, project: ProjectId, id: u64) -> bool {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        lines.remove(&(project, id)).is_some()
    }

    /// Every line still waiting, by project and id, taken once.
    pub(super) fn take_all(&self) -> Vec<(ProjectId, u64, Journal)> {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all: Vec<_> = (lines.drain())
            .map(|((project, id), journal)| (project, id, journal))
            .collect();
        all.sort_by_key(|(_, id, _)| *id);
        all
    }

    pub(super) fn hold_began(&self) {
        *self.holds.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    pub(super) fn hold_ended(&self) {
        *self.holds.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
    }

    /// How many bind holds there are.
    pub(super) fn holds(&self) -> usize {
        *self.holds.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
