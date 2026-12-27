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
    /// ticket, for its answer to claim. A lane that said nothing is not
    /// kept (its answer is not sent, or has nothing to say).
    pub(super) fn keep(&self, records: &[String], admission: &[String]) -> u64 {
        let mut kept = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        kept.next += 1;
        let ticket = kept.next;
        for (is_admission, said) in [(false, records), (true, admission)] {
            if !said.is_empty() {
                kept.lines.insert((ticket, is_admission), said.to_vec());
            }
        }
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

#[cfg(test)]
mod tests {
    use super::{Kept, Lane};

    /// A close whose admission lines all were written keeps nothing for
    /// them: once its one answer claims its edit lines, nothing is left.
    #[test]
    fn a_lane_that_said_nothing_is_not_kept() {
        let kept = Kept::default();
        let ticket = kept.keep(&["edit line".to_string()], &[]);

        assert!(kept.claim(ticket, Lane::Records));

        let said = kept.said.lock().expect("lock");
        assert!(said.lines.is_empty(), "{:?}", said.lines.keys());
    }

    /// An answer handled after the quit said its lines says nothing.
    #[test]
    fn an_answer_after_the_quit_took_its_lines_says_nothing() {
        let kept = Kept::default();
        let ticket = kept.keep(&["edit line".to_string()], &["admission".to_string()]);

        assert_eq!(kept.take(), ["edit line", "admission"]);

        assert!(!kept.claim(ticket, Lane::Records));
        assert!(!kept.claim(ticket, Lane::Admission));
    }
}
