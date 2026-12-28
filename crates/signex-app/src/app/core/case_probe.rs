//! What a volume case probe reported (#1447). The probe starts in
//! `handlers/document_files/dir_case.rs`, a project's lands in
//! `handlers/project_case.rs`, and `state/project_case.rs` reads the answer.

/// What the off-thread volume check reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaseProbeOutcome {
    /// The volume answered: `true` when it ignores case.
    Decided(bool),
    /// The probe ran but could not decide (empty, read-only or unreadable
    /// volume).
    Undecided,
    /// The probe could not stat the entry it needed (deleted meanwhile,
    /// permission denied); carries the reason.
    StatFailed(String),
    /// The worker itself failed; carries the reason.
    Failed(String),
}
