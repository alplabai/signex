//! The edits of one `apply_edits` call as sub-steps of its group (#4132):
//! plain data kept in `AgentEdits` by group, for a partial revert, the
//! provenance query and the journal.

use signex_engine::{SubStep, UndoGroupId};

/// The edits of one call, and which of them a partial revert took back,
/// with the step that did.
#[derive(Debug, Default)]
pub(crate) struct CallSteps {
    pub(crate) steps: Vec<SubStep>,
    pub(crate) reverted: Vec<(usize, UndoGroupId)>,
}
