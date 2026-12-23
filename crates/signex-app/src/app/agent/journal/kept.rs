//! What a project's close said, kept until it is said (IO grant series S5a
//! review): by the close's own answer when the window handles it, or by
//! the quit when the app quits first, even after the close's job ended. So
//! each failure is said once, whether or not a quit overlaps the close,
//! and the quit does not wait for the close's later steps to learn them.
//! See `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use super::queue::Lane;

/// The said lines of each close, by its ticket and lane.
#[derive(Default)]
pub(super) struct Kept {
    said: Mutex<KeptSaid>,
}

#[derive(Default)]
struct KeptSaid {
    next: u64,
    /// By ticket, then whether the lines are admission lines.
    lines: BTreeMap<(u64, bool), Vec<String>>,
}

impl Kept {
    /// Keep what a close said, `records` and `admission` apart: its
    /// ticket, for its answer to claim.
    pub(super) fn keep(&self, records: &[String], admission: &[String]) -> u64 {
        let mut kept = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        kept.next += 1;
        let ticket = kept.next;
        kept.lines.insert((ticket, false), records.to_vec());
        kept.lines.insert((ticket, true), admission.to_vec());
        ticket
    }

    /// The close's answer of `lane` is handled: whether it says its lines,
    /// `false` when the quit already said them.
    pub(super) fn claim(&self, ticket: u64, lane: Lane) -> bool {
        let mut kept = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (ticket, lane == Lane::Admission);
        kept.lines.remove(&key).is_some()
    }

    /// The quit's end: every line kept and not claimed, in the order the
    /// closes kept them, taken once to be said by the quit.
    pub(super) fn take(&self) -> Vec<String> {
        let mut kept = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut kept.lines)
            .into_values()
            .flatten()
            .collect()
    }
}
