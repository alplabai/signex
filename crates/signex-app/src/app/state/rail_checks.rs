//! The finished rail renames whose nets are still to be compared (#4071):
//! queued by the write, taken by the update loop.

use super::DocumentState;
use crate::app::core::rail_rename::RailCheck;

impl DocumentState {
    /// Keep `check` until the update loop starts it.
    pub(crate) fn queue_rail_check(&mut self, check: RailCheck) {
        self.rail_rename.checks.push(check);
    }

    /// The checks queued since the last call.
    pub(crate) fn take_rail_checks(&mut self) -> Vec<RailCheck> {
        std::mem::take(&mut self.rail_rename.checks)
    }
}
