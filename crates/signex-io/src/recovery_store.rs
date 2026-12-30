//! The port for recovery copies: what autosave keeps of a document with
//! unsaved edits, in one folder outside every project (ADR-0006, port table:
//! `RecoveryStore`, 5a). Each request is one effect of the adapter and
//! answers once. Completion-style, like every driven port.
//!
//! Every adapter keeps four rules. A copy is removed only when it was asked
//! for or holds the very bytes it was compared with. A copy that loses to a
//! newer one is set aside or left where it is, never replaced. A write that
//! fails leaves the older copy whole. A move is recorded before it is made
//! and the record goes last, so a move that stopped half way is finished by
//! a later one.
//!
//! A file is named by its name alone in every answer; the folder is the
//! caller's to add. `why` carries the platform's own words. Nothing here is
//! worded for a person.

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use crate::{EffectScope, RecoveryNames, Reply, StoreKey};

/// Most owed moves one [`RecoveryStore::finish_moves`] makes. The pass at the
/// start of the app holds the first frame; the rest stay recorded.
pub const MAX_OWED_MOVES_PER_PASS: usize = 256;

/// What a request answered, and what it met on the way, in order. The notes
/// stand also when the request was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryNoted<T> {
    pub outcome: Result<T, RecoveryRefusal>,
    pub notes: Vec<RecoveryNote>,
}

/// Why a request was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveryRefusal {
    /// The copy was not written; an older one is as it was.
    NotWritten {
        copy: String,
        why: String,
    },
    NotRemoved {
        copy: String,
        why: String,
    },
    /// The move of a copy to its document's new name.
    NotMoved {
        copy: String,
        to: String,
        why: String,
    },
    /// The move of a copy under an old name to the current one.
    NotAdopted {
        copy: String,
        to: String,
        why: String,
    },
    /// `copy` could not be set aside beside `beside`.
    NotSetAside {
        copy: String,
        beside: String,
        why: String,
    },
    /// The copy to set aside is gone.
    SetAsideGone {
        copy: String,
    },
    /// Every set-aside name beside `copy` is taken.
    NoFreeName {
        copy: String,
    },
    /// `second` is another name of `copy`'s file and could not be dropped.
    SecondNameNotDropped {
        second: String,
        copy: String,
        why: String,
    },
    CopyMissing {
        copy: String,
        why: String,
    },
    CopyUnreadable {
        copy: String,
        why: String,
    },
    /// The copy could not be compared; it stays.
    DocumentUnreadable {
        document: StoreKey,
        why: String,
    },
    RecordNotWritten {
        record: String,
        why: String,
    },
    /// The recovery folder cannot be read or there is none.
    FolderUnusable {
        why: String,
    },
    /// The scope does not name the document.
    NotPermitted {
        document: StoreKey,
    },
}

impl RecoveryNames {
    /// Whether the document's copy may be handed out under `scope`: its read
    /// confine holds the document.
    pub fn readable_in(&self, scope: &EffectScope) -> Result<(), RecoveryRefusal> {
        self.held_by(scope.confine().read())
    }

    /// Whether the document's copy may be changed under `scope`: its write
    /// confine holds the document.
    pub fn writable_in(&self, scope: &EffectScope) -> Result<(), RecoveryRefusal> {
        self.held_by(scope.confine().write())
    }

    fn held_by(&self, roots: &BTreeSet<StoreKey>) -> Result<(), RecoveryRefusal> {
        let document = self.document();
        match roots.iter().any(|root| document.starts_with(root)) {
            true => Ok(()),
            false => Err(RecoveryRefusal::NotPermitted {
                document: document.clone(),
            }),
        }
    }
}

/// What a request met that its caller may want to say.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveryNote {
    /// Of two copies of `document`, `older` was set aside as `aside`.
    SetAside {
        document: StoreKey,
        older: String,
        newer: String,
        aside: String,
    },
    /// A copy under an old name is older than the current one and stays.
    LeftUnderOldName { document: StoreKey, copy: String },
    /// The name merges spellings and another file has one of them: the copy
    /// stays where it is.
    MayBelongToAnother { document: StoreKey, copy: String },
    /// A copy is named like the document, under no name of it.
    UnmatchedName { document: StoreKey, copy: String },
    /// The record of a move could not be read; it stays.
    RecordUnreadable { record: String, why: String },
    /// The record of a finished move could not be removed.
    RecordNotCleared { record: String, why: String },
    /// `to` is not where `from` moved to: the record is gone, the copy stays.
    MoveDropped { from: StoreKey, to: StoreKey },
    /// The copy still waits for its move; the record stays.
    StillOwed {
        copy: String,
        to: String,
        refusal: RecoveryRefusal,
    },
    /// More moves are owed than one pass makes.
    LeftForNextPass { owed: usize, left: usize },
    /// The copy of a closed document stays under its old name.
    NotCarried {
        document: StoreKey,
        to: StoreKey,
        copy: String,
        refusal: RecoveryRefusal,
    },
    /// A step failed and the request went on without it.
    WentOnWithout(RecoveryRefusal),
}

/// How a move ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyMove {
    /// The copy sits under the new name.
    Landed,
    /// There was no copy to move.
    NothingToMove,
    /// The new name held a copy: the newest is there, the other set aside.
    TakenResolved,
}

/// One recorded move, as its record holds it: each document's whole path as
/// one root key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwedMove {
    /// The record's own name in the store.
    pub record: String,
    pub from: StoreKey,
    pub to: StoreKey,
}

/// An owed move with the names of both documents, to be finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwedMoveNames {
    pub record: String,
    pub from: RecoveryNames,
    pub to: RecoveryNames,
}

/// What [`RecoveryStore::finish_moves`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FinishedMoves {
    /// Copies now under their new name.
    pub moved: usize,
    /// Moves that still fail; their records stay.
    pub failed: Vec<OwedMove>,
}

/// What a copy is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareWith {
    /// The document's own file. A copy under an old name is brought to the
    /// current one first.
    Document,
    /// These bytes, for a document that is no file.
    Bytes(Vec<u8>),
}

/// What a copy means for its document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyState {
    NoCopy,
    /// The copy held the document's bytes and is gone.
    RemovedIdentical,
    Differs(DifferingCopy),
}

/// A copy that stays, since it holds other bytes than its document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferingCopy {
    pub written: SystemTime,
    /// When the document was written; `None` when it has no readable time or
    /// is no file.
    pub document_written: Option<SystemTime>,
    /// The copy's bytes, when it was compared with given ones.
    pub bytes: Option<Vec<u8>>,
}

/// What [`RecoveryStore::sweep_temp_files`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweptTempFiles {
    pub removed: usize,
    pub failed: usize,
    pub first_failure: Option<TempFileKept>,
}

/// A temp file the sweep could not remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempFileKept {
    pub name: String,
    pub why: String,
}

/// The copy of one closed document whose folder is renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedCopy {
    /// The names under every spelling the copy may be filed by, the
    /// document's own first.
    pub from: Vec<RecoveryNames>,
    pub to: RecoveryNames,
}

/// The closed documents of a folder rename. `owed` are the moves recorded
/// before it: a copy whose earlier move is still owed is found through them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderMoves {
    pub copies: Vec<ClosedCopy>,
    pub owed: Vec<OwedMoveNames>,
}

/// One move recorded for a folder rename, and where the copy was owed before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedMove {
    pub from: RecoveryNames,
    pub to: StoreKey,
    pub previous: Option<StoreKey>,
}

/// Keeping recovery copies.
///
/// The scope of a request that names one document must name it too: in its
/// read confine to hand out a copy ([`read`](Self::read),
/// [`check`](Self::check)), in its write confine to write or remove one. The
/// others only tidy the store's own folder and ask nothing of the scope.
pub trait RecoveryStore: Send + Sync {
    /// Keep `bytes` as the copy of a document, whole or not at all. The
    /// folder is made when it is missing.
    fn write(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        bytes: Vec<u8>,
        reply: Reply<RecoveryNoted<()>>,
    );

    /// Remove the copy of a document, then the record of its move. A copy
    /// already gone is done.
    fn remove(&self, scope: &EffectScope, names: RecoveryNames, reply: Reply<RecoveryNoted<()>>);

    /// Move the copy of `from` to `to`, after the document moved there. The
    /// move is recorded first; the record goes once it is done.
    fn move_copy(
        &self,
        scope: &EffectScope,
        from: RecoveryNames,
        to: RecoveryNames,
        reply: Reply<RecoveryNoted<CopyMove>>,
    );

    /// Forget the owed move of `from`'s copy, only while its record names one
    /// of `targets`.
    fn forget_move(
        &self,
        scope: &EffectScope,
        from: RecoveryNames,
        targets: Vec<StoreKey>,
        reply: Reply<RecoveryNoted<()>>,
    );

    /// Every recorded move.
    fn owed_moves(&self, scope: &EffectScope, reply: Reply<RecoveryNoted<Vec<OwedMove>>>);

    /// Finish the given moves, at most [`MAX_OWED_MOVES_PER_PASS`], and with
    /// `into` only those whose copy is owed to that document. A move whose
    /// record is gone or names another one meanwhile is passed over. Never
    /// asks a volume for its case rule (only `into` needs one): a copy moves
    /// to the same form of the new names.
    fn finish_moves(
        &self,
        scope: &EffectScope,
        moves: Vec<OwedMoveNames>,
        into: Option<StoreKey>,
        reply: Reply<RecoveryNoted<FinishedMoves>>,
    );

    /// Decide by their bytes what the copy of a document means, and remove
    /// one that holds nothing new.
    fn check(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        with: CompareWith,
        reply: Reply<RecoveryNoted<CopyState>>,
    );

    /// Read the copy under the current name.
    fn read(&self, scope: &EffectScope, names: RecoveryNames, reply: Reply<RecoveryNoted<Vec<u8>>>);

    /// Remove temp files a stopped write left, those at least `min_age` old.
    fn sweep_temp_files(
        &self,
        scope: &EffectScope,
        min_age: Duration,
        reply: Reply<RecoveryNoted<SweptTempFiles>>,
    );

    /// Before a folder is renamed: record the move of each closed document's
    /// copy.
    fn record_folder_moves(
        &self,
        scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<Vec<RecordedMove>>>,
    );

    /// The folder was not renamed: take the records back, and restore the
    /// ones they replaced.
    fn take_back_folder_moves(
        &self,
        scope: &EffectScope,
        recorded: Vec<RecordedMove>,
        reply: Reply<RecoveryNoted<()>>,
    );

    /// The folder was renamed: move each closed document's copy. One that
    /// stays is a [`RecoveryNote::NotCarried`].
    fn carry_folder_moves(
        &self,
        scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<()>>,
    );
}
