//! The kinds whose content changes the revision tracker finds by comparing
//! states (`state/revisions.rs`, ADR-0008 D7).

use std::path::{Path, PathBuf};

use super::document_kinds;
use crate::app::state::DocumentState;

/// What tells two states of one held document apart: the instance that holds
/// it, and its revision, a value no other state had.
pub(crate) type HeldState = (u64, u64);

/// The held documents of one kind and their states.
pub(crate) trait TrackedStates: Sync {
    fn states<'a>(
        &self,
        docs: &'a DocumentState,
    ) -> Box<dyn Iterator<Item = (&'a PathBuf, HeldState)> + 'a>;

    /// The state of the document held at `path`.
    fn state(&self, docs: &DocumentState, path: &Path) -> Option<HeldState>;
}

/// The kinds the tracker compares.
pub(crate) fn tracked_kinds() -> impl Iterator<Item = &'static dyn TrackedStates> {
    (document_kinds().into_iter()).filter_map(|kind| kind.tracked_states())
}
