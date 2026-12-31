//! The one effect of the recovery copies, over the required `RecoveryStore`
//! (ADR-0006, port table: `RecoveryStore`, 5a). One request is one call of
//! the port and one answer.

use std::time::{Duration, SystemTime};

use signex_commands::capability::Capability;
use signex_io::{
    CompareWith, CopyMove, CopyState, EffectScope, FinishedMoves, FolderMoves, OwedMove,
    OwedMoveNames, ReadCopy, RecordedMove, RecoveryNames, RecoveryNoted, RecoveryStore, Reply,
    StoreKey, SweptTempFiles,
};

use super::{EffectResult, PortSet};

/// The old and the new path of a renamed project folder, each as the key of
/// the documents below it (`core::recovery_names::folder_key`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenamedFolder {
    pub(crate) from: StoreKey,
    pub(crate) to: StoreKey,
}

/// One request to the store of recovery copies; [`RecoveryStore`] says what
/// each does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecoveryRequest {
    Write {
        names: RecoveryNames,
        bytes: Vec<u8>,
    },
    Remove(RecoveryNames),
    Move {
        from: RecoveryNames,
        to: RecoveryNames,
    },
    ForgetMove {
        from: RecoveryNames,
        targets: Vec<StoreKey>,
    },
    OwedMoves,
    FinishMoves {
        moves: Vec<OwedMoveNames>,
        into: Option<StoreKey>,
    },
    Check {
        names: RecoveryNames,
        with: CompareWith,
    },
    Read(RecoveryNames),
    SweepTempFiles {
        min_age: Duration,
        now: SystemTime,
    },
    RecordFolderMoves {
        folder: RenamedFolder,
        moves: FolderMoves,
    },
    TakeBackFolderMoves {
        folder: RenamedFolder,
        recorded: Vec<RecordedMove>,
    },
    CarryFolderMoves {
        folder: RenamedFolder,
        moves: FolderMoves,
    },
}

/// What a [`RecoveryRequest`] answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecoveryOutcome {
    /// A write, a removal, or a change of the move records.
    Done(RecoveryNoted<()>),
    Moved(RecoveryNoted<CopyMove>),
    Owed(RecoveryNoted<Vec<OwedMove>>),
    Finished(RecoveryNoted<FinishedMoves>),
    Checked(RecoveryNoted<CopyState>),
    Read(RecoveryNoted<ReadCopy>),
    Swept(RecoveryNoted<SweptTempFiles>),
    Recorded(RecoveryNoted<Vec<RecordedMove>>),
}

impl RecoveryRequest {
    /// Handing out a copy and listing the owed moves read; everything else,
    /// a check included, may change the recovery folder.
    pub(super) const fn needs(&self) -> Capability {
        match self {
            Self::OwedMoves | Self::Read(_) => Capability::Read,
            Self::Write { .. }
            | Self::Remove(_)
            | Self::Move { .. }
            | Self::ForgetMove { .. }
            | Self::FinishMoves { .. }
            | Self::Check { .. }
            | Self::SweepTempFiles { .. }
            | Self::RecordFolderMoves { .. }
            | Self::TakeBackFolderMoves { .. }
            | Self::CarryFolderMoves { .. } => Capability::Save,
        }
    }

    /// The documents, or the renamed folder, the request is about. The names
    /// inside a list of moves are not here, and a pass over the store's own
    /// records names none: the store checks each of those against the scope
    /// (`RecoveryStore`).
    pub(super) fn keys(&self) -> Vec<&StoreKey> {
        match self {
            Self::Write { names, .. }
            | Self::Remove(names)
            | Self::Check { names, .. }
            | Self::Read(names) => vec![names.document()],
            Self::Move { from, to } => vec![from.document(), to.document()],
            Self::ForgetMove { from, targets } => {
                std::iter::once(from.document()).chain(targets).collect()
            }
            Self::FinishMoves { into, .. } => into.iter().collect(),
            Self::OwedMoves | Self::SweepTempFiles { .. } => Vec::new(),
            Self::RecordFolderMoves { folder, .. }
            | Self::TakeBackFolderMoves { folder, .. }
            | Self::CarryFolderMoves { folder, .. } => vec![&folder.from, &folder.to],
        }
    }

    pub(super) fn perform(
        self,
        store: &dyn RecoveryStore,
        scope: &EffectScope,
        reply: Reply<EffectResult>,
    ) {
        let reply = reply.map(EffectResult::RecoveryAnswered);
        match self {
            Self::Write { names, bytes } => {
                store.write(scope, names, bytes, reply.map(RecoveryOutcome::Done));
            }
            Self::Remove(names) => store.remove(scope, names, reply.map(RecoveryOutcome::Done)),
            Self::Move { from, to } => {
                store.move_copy(scope, from, to, reply.map(RecoveryOutcome::Moved));
            }
            Self::ForgetMove { from, targets } => {
                store.forget_move(scope, from, targets, reply.map(RecoveryOutcome::Done));
            }
            Self::OwedMoves => store.owed_moves(scope, reply.map(RecoveryOutcome::Owed)),
            Self::FinishMoves { moves, into } => {
                store.finish_moves(scope, moves, into, reply.map(RecoveryOutcome::Finished));
            }
            Self::Check { names, with } => {
                store.check(scope, names, with, reply.map(RecoveryOutcome::Checked));
            }
            Self::Read(names) => store.read(scope, names, reply.map(RecoveryOutcome::Read)),
            Self::SweepTempFiles { min_age, now } => {
                store.sweep_temp_files(scope, min_age, now, reply.map(RecoveryOutcome::Swept));
            }
            Self::RecordFolderMoves { moves, .. } => {
                store.record_folder_moves(scope, moves, reply.map(RecoveryOutcome::Recorded));
            }
            Self::TakeBackFolderMoves { recorded, .. } => {
                store.take_back_folder_moves(scope, recorded, reply.map(RecoveryOutcome::Done));
            }
            Self::CarryFolderMoves { moves, .. } => {
                store.carry_folder_moves(scope, moves, reply.map(RecoveryOutcome::Done));
            }
        }
    }
}

impl PortSet {
    /// The store of the recovery copies.
    #[must_use]
    pub fn with_recovery_store(self, store: Box<dyn RecoveryStore>) -> Self {
        Self {
            recovery_store: Some(store),
            ..self
        }
    }
}
