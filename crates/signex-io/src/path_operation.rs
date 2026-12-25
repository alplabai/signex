//! The two composite path operations of `DocumentStore`
//! (`docs/architecture/write-ledger.md`, B3, B5 and E2). The core plans the
//! keys and the bytes; the store checks every expectation, applies the plan
//! and undoes it inside the one call. It never learns what a sheet, a
//! project or a library is.

use std::time::Instant;

use crate::{Failure, StoreKey, VersionToken};

/// Replace the document at `key`, which must still be `version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewrite {
    pub key: StoreKey,
    pub version: VersionToken,
    pub bytes: Vec<u8>,
}

/// Move the document at `from`, which must still be `version`, to `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveIntent {
    pub from: StoreKey,
    pub to: StoreKey,
    pub version: VersionToken,
    pub destination: Destination,
}

/// What a move may find at its destination. It never replaces a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Nothing.
    Absent,
    /// Nothing, or the source itself under another spelling (a case-only
    /// rename where the store folds case). The move then goes through
    /// `temp`, a name beside the source.
    AbsentOrSource { temp: StoreKey },
}

/// An optional move, then the project file's rewrite, then the parents'
/// rewrites. A failed entry undoes the move; a failed parent is left as it
/// is and named in [`OperationOutcome::kept`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetargetEntry {
    pub moving: Option<MoveIntent>,
    pub entry: Option<Rewrite>,
    pub parents: Vec<Rewrite>,
    /// As [`crate::DocumentWrite::deadline`].
    pub deadline: Instant,
}

/// The project file's rewrite, then the removals: each of `to_bin` in order,
/// then each of `folders` that is empty by then. A first removal the bin
/// refuses puts the entry back; a later one is left and named in
/// [`OperationOutcome::kept`]. Nothing is ever removed permanently except an
/// empty folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveEntry {
    pub entry: Option<Rewrite>,
    pub to_bin: Vec<ToBin>,
    pub folders: Vec<StoreKey>,
    /// As [`crate::DocumentWrite::deadline`].
    pub deadline: Instant,
}

impl RetargetEntry {
    /// Every key the operation may touch.
    #[must_use]
    pub fn keys(&self) -> Vec<&StoreKey> {
        let moving = self.moving.iter().flat_map(|moving| {
            let temp = match &moving.destination {
                Destination::Absent => None,
                Destination::AbsentOrSource { temp } => Some(temp),
            };
            [&moving.from, &moving.to].into_iter().chain(temp)
        });
        let written = self.entry.iter().chain(&self.parents);
        moving.chain(written.map(|write| &write.key)).collect()
    }
}

impl RemoveEntry {
    /// Every key the operation may touch.
    #[must_use]
    pub fn keys(&self) -> Vec<&StoreKey> {
        (self.entry.iter().map(|write| &write.key))
            .chain(self.to_bin.iter().map(ToBin::key))
            .chain(&self.folders)
            .collect()
    }
}

/// One removal: the key goes to the store's bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToBin {
    /// A document that must still be `version`.
    Document {
        key: StoreKey,
        version: VersionToken,
    },
    /// A folder with everything in it, as one item.
    // shortcut: its content is not checked, upgrade with itemised binning
    // (#4279).
    WholeFolder(StoreKey),
}

impl ToBin {
    /// The key that goes.
    #[must_use]
    pub fn key(&self) -> &StoreKey {
        match self {
            Self::Document { key, .. } | Self::WholeFolder(key) => key,
        }
    }
}

/// Why a step of a path operation did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotDone {
    /// The document is not the version the plan expects; `observed` is what
    /// is there, `None` when nothing is.
    Changed { observed: Option<VersionToken> },
    /// Something else is at a move's destination.
    Taken,
    /// A folder to remove holds something.
    NotEmpty,
    /// The store could not do the step.
    Failed(Failure),
}

/// How a path operation ended (write-ledger.md, B5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndReason {
    /// Every step the operation depends on landed.
    Done,
    /// It stopped at `key`; the disk states say what was undone.
    Stopped { key: StoreKey, why: NotDone },
    /// The store does not do this operation; nothing was touched.
    Unsupported,
}

/// What is at a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
    Present(VersionToken),
    Absent,
}

/// What is known of one key after the operation (write-ledger.md, B5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskState {
    Unchanged,
    /// The plan's step took effect.
    Applied(Observed),
    /// The step took effect and was undone.
    UndoneTo(Observed),
    /// It cannot be said what is there.
    Unknown,
}

/// What a path operation did, key by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationOutcome {
    pub ended: EndReason,
    /// The state of every key of the plan.
    pub disk: Vec<(StoreKey, DiskState)>,
    /// Keys whose step landed though the store reported a failure after it
    /// (a flush).
    pub durability: Vec<StoreKey>,
    /// Keys left as they were while the operation went on, or that could
    /// not be undone, each with why.
    pub kept: Vec<(StoreKey, NotDone)>,
}

impl OperationOutcome {
    /// The answer of a store that does not do the operation.
    #[must_use]
    pub fn unsupported() -> Self {
        Self {
            ended: EndReason::Unsupported,
            disk: Vec::new(),
            durability: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// The state of `key`: `Unchanged` when the plan did not name it.
    #[must_use]
    pub fn state(&self, key: &StoreKey) -> &DiskState {
        self.disk
            .iter()
            .find(|(of, _)| of == key)
            .map_or(&DiskState::Unchanged, |(_, state)| state)
    }
}
