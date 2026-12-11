//! What `Service` may do (ADR-0008 D7, "`Service` rows"): exactly these, and
//! no catalog command. A `Service` call is one the core's own policy or
//! timer adapter makes with the handle the core issued (D3).

/// A `Service` row. It never writes a document, saves, exports, commits or
/// runs an editing command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ServiceRow {
    /// Apply a policy snapshot (D6).
    ApplyPolicySnapshot,
    /// Write a recovery copy (autosave), under the fence check of D11.
    WriteRecoveryCopy,
    /// Remove a recovery copy (eviction), under the fence check of D11.
    RemoveRecoveryCopy,
    /// Write a set-aside copy of D11, the `run-ended` copies of an agent
    /// branch's dirty documents included (D8).
    WriteSetAsideCopy,
    RenewLease,
    ExpireLease,
    ReleaseLease,
    /// Settle the owed work and core-held drafts of a document whose lease
    /// ends, or that is in `settle-owed` when its owed write completes or is
    /// posted `Lost`, as the holder's own steps (D11). It starts no new edit.
    SettleOwedWork,
    /// Read for the external-change poll (D21).
    PollExternalChanges,
}

impl ServiceRow {
    pub const ALL: [Self; 9] = [
        Self::ApplyPolicySnapshot,
        Self::WriteRecoveryCopy,
        Self::RemoveRecoveryCopy,
        Self::WriteSetAsideCopy,
        Self::RenewLease,
        Self::ExpireLease,
        Self::ReleaseLease,
        Self::SettleOwedWork,
        Self::PollExternalChanges,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::ApplyPolicySnapshot => "apply-policy-snapshot",
            Self::WriteRecoveryCopy => "write-recovery-copy",
            Self::RemoveRecoveryCopy => "remove-recovery-copy",
            Self::WriteSetAsideCopy => "write-set-aside-copy",
            Self::RenewLease => "renew-lease",
            Self::ExpireLease => "expire-lease",
            Self::ReleaseLease => "release-lease",
            Self::SettleOwedWork => "settle-owed-work",
            Self::PollExternalChanges => "poll-external-changes",
        }
    }
}
