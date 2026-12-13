//! What `Service` may do (ADR-0008 D7, "`Service` rows"): exactly these, and
//! no catalog command. A `Service` call is one the core's own policy or
//! timer adapter makes with the handle the core issued (D3).

/// Declares [`ServiceRow`], [`ServiceRow::ALL`] and [`ServiceRow::name`] from
/// one list, so `ALL` cannot miss a row: a row missing there would escape
/// the golden table and the name tests (#3823).
macro_rules! service_rows {
    ($($(#[$doc:meta])* $row:ident => $name:literal,)+) => {
        /// A `Service` row. It never writes a document, saves, exports,
        /// commits or runs an editing command.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum ServiceRow {
            $($(#[$doc])* $row,)+
        }

        impl ServiceRow {
            /// Every row, in declaration order.
            pub const ALL: [Self; [$($name),+].len()] = [$(Self::$row),+];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$row => $name,)+
                }
            }
        }
    };
}

service_rows! {
    /// Apply a policy snapshot (D6).
    ApplyPolicySnapshot => "apply-policy-snapshot",
    /// Write a recovery copy (autosave), under the fence check of D11.
    WriteRecoveryCopy => "write-recovery-copy",
    /// Remove a recovery copy (eviction), under the fence check of D11.
    RemoveRecoveryCopy => "remove-recovery-copy",
    /// Write a set-aside copy of D11, the `run-ended` copies of an agent
    /// branch's dirty documents included (D8).
    WriteSetAsideCopy => "write-set-aside-copy",
    RenewLease => "renew-lease",
    ExpireLease => "expire-lease",
    ReleaseLease => "release-lease",
    /// Settle the owed work and core-held drafts of a document whose lease
    /// ends, or that is in `settle-owed` when its owed write completes or is
    /// posted `Lost`, as the holder's own steps (D11). It starts no new edit.
    SettleOwedWork => "settle-owed-work",
    /// Read for the external-change poll (D21).
    PollExternalChanges => "poll-external-changes",
}
