//! The agent journals (#2253): a persistent, append-safe record, per project
//! under `.signex/`, of what agents changed (`agent-edits.jsonl`), who
//! connected with what rights (`agent-access.jsonl`) and what admission
//! decided (`agent-admission.jsonl`, ADR-0008 D7). One JSON object per
//! line, every line `"v": 1`.
//!
//! - [`entry`]: the line types, their size cap, the replay check.
//! - [`append`]: the three journals. The write itself (lock, one `write`,
//!   no links followed, private files, rotation at the line cap) is the
//!   `JournalSink` adapter's (`signex-io-native`, IO grant series S4).
//! - [`read`]: what a journal's bytes hold, as the viewer and the commit
//!   summary report them; the bytes come through the `JournalReader` port
//!   (`summary_read`, IO grant series S5a).
//! - [`queue`], [`record`], [`admission`], `enqueue`: the app side: the lines
//!   built from what `update` knows, each stamped by admission for its
//!   project instance and queued in order, performed off the update thread
//!   through the `JournalSink` port (IO grant series S4).
//! - [`summary`]: the per-file edit list a save commit carries in its body.
//!
//! The rules, the formats and the failure handling are in
//! `docs/AGENT_JOURNALS.md`.

mod admission;
pub mod append;
mod bind_waits;
pub(crate) mod enqueue;
pub mod entry;
pub(crate) mod flush;
mod gate;
mod gate_state;
mod kept;
pub(crate) mod queue;
pub mod read;
pub(crate) mod record;
pub(crate) mod said;
mod sub_steps;
pub(crate) mod summary;
pub(crate) mod summary_read;

pub(crate) use admission::journal_beyond_class;
pub use append::Journal;
pub use entry::{
    AccessEntry, AdmissionEntry, BeyondClass, EditEntry, JOURNAL_VERSION, MAX_ENTRY_BYTES,
    MIN_LINE_BYTES,
};
pub use queue::Lane;
pub use read::Report;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod tests_support;
