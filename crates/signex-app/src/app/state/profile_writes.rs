//! Writes to the rule-profile write order (`DocumentState::profile_writes`,
//! `app/core/checks/profile_writes.rs`; #4197). The writes are plain data;
//! the shell joins one to its gate only when it runs it. The gate,
//! `Signex::profile_write_gate`, is what every runner of a write shares while
//! it runs (`rule_profile_ui::WriteGate`); it is never core state.

use super::DocumentState;
use crate::app::core::checks::missing_profile_changes::{MissingChange, MissingChanges};
use crate::app::core::checks::profile_writes::{
    OrderedWrite, ProfileWriteDecision, ProfileWriteEnd, ProfileWriteTarget, QueuedWrite,
};

impl DocumentState {
    /// Queue `write` for the profile `name`; returns the write to start now
    /// when none is running (`ProfileWriteOrder::submit`).
    pub(crate) fn order_profile_write(
        &mut self,
        name: &str,
        write: QueuedWrite,
    ) -> Option<OrderedWrite> {
        self.profile_writes.submit(name, write)
    }

    /// Whether the failed write `seq` of the profile `key` may run again
    /// (`ProfileWriteOrder::may_run_again`).
    pub(crate) fn may_run_profile_write_again(&self, key: &str, seq: u64) -> bool {
        self.profile_writes.may_run_again(key, seq)
    }

    /// The failed library-profile edits their files still lack (#4220).
    pub(crate) fn missing_profile_changes(&self) -> &MissingChanges {
        self.profile_writes.missing()
    }

    /// Drop the missing change `seq`; returns it, if it was listed.
    pub(crate) fn drop_missing_profile_change(&mut self, seq: u64) -> Option<MissingChange> {
        self.profile_writes.missing_mut().drop_change(seq)
    }

    /// The profile `old` was renamed to `new`, or deleted (`new` is `None`):
    /// its missing changes follow it, or go with it.
    pub(crate) fn missing_profile_changes_follow(&mut self, old: &str, new: Option<&str>) {
        let missing = self.profile_writes.missing_mut();
        match new {
            Some(new) => missing.renamed(old, new),
            None => missing.deleted(old),
        }
    }

    /// The missing changes, for tests that list one directly.
    #[cfg(test)]
    pub(crate) fn missing_profile_changes_mut(&mut self) -> &mut MissingChanges {
        self.profile_writes.missing_mut()
    }

    /// The running write ended; returns the next one to start, if any.
    pub(crate) fn finish_profile_write(&mut self) -> Option<OrderedWrite> {
        self.profile_writes.finished()
    }

    /// What the end of the write `seq` of the profile `key` changes; an end
    /// no newer than the newest end applied for that profile changes nothing
    /// (`ProfileWriteOrder::end`).
    pub(crate) fn decide_profile_write_end(
        &mut self,
        target: ProfileWriteTarget,
        key: &str,
        seq: u64,
        end: ProfileWriteEnd<'_>,
    ) -> ProfileWriteDecision {
        self.profile_writes.end(target, key, seq, end)
    }

    /// The write handed to a worker that has not reported yet.
    pub(crate) fn running_profile_write(&self) -> Option<&OrderedWrite> {
        self.profile_writes.running()
    }

    /// The running profile write and every waiting one, oldest first.
    pub(crate) fn queued_profile_writes(&self) -> Vec<OrderedWrite> {
        self.profile_writes.pending()
    }

    /// No profile write is running or waiting.
    pub(crate) fn profile_writes_idle(&self) -> bool {
        self.profile_writes.is_idle()
    }
}
