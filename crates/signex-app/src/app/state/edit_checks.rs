//! The writes to the kept checks of edits, which live in the core
//! (`DocumentState::edit_checks`, `app/core/checks/edit_checks.rs`; #4139).
//! Reads go through the field; a handler writes through these.

use std::path::Path;
use std::sync::Arc;

use super::DocumentState;
use crate::app::core::checks::edit_checks::CheckedBoard;

impl DocumentState {
    /// [`EditChecks::keep`](crate::app::core::checks::edit_checks::EditChecks::keep).
    pub(crate) fn keep_edit_checks(&mut self, checks: &[Arc<CheckedBoard>]) {
        self.edit_checks.keep(checks);
    }

    /// [`EditChecks::forget`](crate::app::core::checks::edit_checks::EditChecks::forget).
    pub(crate) fn forget_edit_checks(&mut self, path: &Path) {
        self.edit_checks.forget(path);
    }
}
