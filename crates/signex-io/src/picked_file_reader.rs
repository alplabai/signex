//! The port that reads one file a person picked outside the store (ADR-0006,
//! port table: the picked-file port). Kept apart from
//! [`crate::DocumentStore`], which reaches bound roots only.
//! Completion-style, like every driven port.

use crate::{EffectScope, ReadOutcome, Reply, StoreKey};

/// Reading a file the person picked.
pub trait PickedFileReader: Send + Sync {
    /// Read the whole of `file`, which `scope`'s read confine names itself.
    /// The adapter reaches its folder for this one read and keeps no hold on
    /// it. A key the confine does not name exactly, and a link that leads
    /// out of the file's own folder, are `Failure::RefusedReference`.
    fn read_picked(&self, scope: &EffectScope, file: StoreKey, reply: Reply<ReadOutcome>);
}
