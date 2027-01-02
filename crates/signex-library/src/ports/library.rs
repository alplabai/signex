//! `LibraryStore`: open libraries and everything read from or written to them.
//!
//! The caller keeps the write order between requests (the library's turn,
//! docs/architecture/library-writes.md); the adapter keeps the file lock, the
//! row locks and their waits inside one request.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_io::{EffectScope, Reply, StoreKey};
use uuid::Uuid;

use crate::adapter::{
    CommitOutcome, HeldBackFile, LibraryError, PrimitiveSummary, UncommittedChanges,
};
use crate::alternate_supply::RowAlternateSupply;
use crate::cascade::{CascadeReport, PrimitiveSave};
use crate::component::ComponentRow;
use crate::identity::RowId;
use crate::library_file::{ClassEntry, LibraryProvenance};
use crate::manifest::Manifest;
use crate::picture_asset::PictureFile;
use crate::pricing::RowPricing;
use crate::primitive::{Footprint, FootprintFile, SimModel, Symbol, SymbolFile};

/// The open libraries of one host.
pub trait LibraryStore: Send + Sync {
    /// Do `request` within `scope` and answer once. Requests on one library
    /// that overlap keep the order of its own locks, no other.
    fn run(&self, scope: &EffectScope, request: LibraryRequest, reply: Reply<LibraryOutcome>);
}

pub type LibraryOutcome = Result<LibraryAnswer, LibraryError>;

/// One request about the library whose `.snxlib` file `library` names.
#[derive(Debug)]
pub enum LibraryRequest {
    /// Open the library and keep it open, once per file. One already open
    /// the same way answers with what it is; one open another way stays as
    /// it is, and the request is refused with [`LibraryError::Conflict`].
    Mount {
        library: StoreKey,
        access: MountAccess,
    },
    /// Close it. Row locks are given up first, by [`LockAsk::Release`]; one
    /// that was not lapses on the server.
    Release { library: StoreKey },
    /// Answer `questions` in their order, each with its own failure.
    Read {
        library: StoreKey,
        questions: Vec<LibraryQuestion>,
    },
    /// Open the library's own files to read them, answer as
    /// [`Self::Read`] does, and close them. Whether the library is open, how,
    /// and its row locks stay as they were. One on a library server has no
    /// files to read and is refused: it is read while open.
    ReadOnce {
        library: StoreKey,
        questions: Vec<LibraryQuestion>,
    },
    /// Make one change, committed with `message` where it is versioned.
    Write {
        library: StoreKey,
        change: LibraryChange,
        message: String,
    },
    /// Follow the `.snxlib` file, already renamed on disk, to `to`. It
    /// touches both keys, so it goes under the stamp the rename was admitted
    /// with, whose target is the project's folder.
    Relocate { from: StoreKey, to: StoreKey },
    /// Take, keep or give up the edit lock of a library server's row.
    Lock { library: StoreKey, ask: LockAsk },
}

impl LibraryRequest {
    /// Every key the request touches.
    pub fn keys(&self) -> Vec<&StoreKey> {
        match self {
            Self::Mount { library, .. }
            | Self::Release { library }
            | Self::Read { library, .. }
            | Self::ReadOnce { library, .. }
            | Self::Write { library, .. }
            | Self::Lock { library, .. } => vec![library],
            Self::Relocate { from, to } => vec![from, to],
        }
    }

    /// Whether it needs the right to write the library. A row's edit lock
    /// does, as the write it is taken for; the list of the locks is a read.
    pub const fn writes(&self) -> bool {
        match self {
            Self::Write { .. } | Self::Relocate { .. } => true,
            Self::Lock { ask, .. } => !matches!(ask, LockAsk::List),
            Self::Mount { .. }
            | Self::Release { .. }
            | Self::Read { .. }
            | Self::ReadOnce { .. } => false,
        }
    }
}

/// How a library is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountAccess {
    ReadWrite,
    /// Every write is refused with [`LibraryError::ReadOnly`].
    ReadOnly,
    /// Read-only, and its Git history is not looked at.
    ReadOnlyWithoutHistory,
}

/// What an open library is. Only a relocation changes any of it, its folder.
#[derive(Debug, Clone, PartialEq)]
pub struct MountedLibrary {
    pub manifest: Manifest,
    /// The folder that holds its files; `None` on a library server.
    pub folder: Option<PathBuf>,
    pub provenance: LibraryProvenance,
    pub read_only: bool,
    /// It lives on a library server, so its rows have edit locks.
    pub on_server: bool,
}

/// One thing to read. Its answer is the [`LibraryReply`] of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryQuestion {
    /// The names of the tables.
    Tables,
    Table(String),
    Row(RowAt),
    /// Every row with its table.
    Rows,
    Pricing(String),
    AlternateSupply(String),
    Symbol(Uuid),
    Footprint(Uuid),
    Sim(Uuid),
    Symbols,
    Footprints,
    Sims,
    Classes,
    Uncommitted,
    /// The files its commits had to leave out since the last answer that told
    /// of them. Each is told of once.
    HeldBack,
    /// The stamp of the `.snxlib` file the answers come from: an older one
    /// than the file has now when that could not be read.
    HeldStamp,
}

#[non_exhaustive]
#[derive(Debug)]
pub enum LibraryReply {
    Tables(Vec<String>),
    Table(Vec<ComponentRow>),
    Row(Box<ComponentRow>),
    Rows(Vec<(String, ComponentRow)>),
    Pricing(BTreeMap<Uuid, RowPricing>),
    AlternateSupply(BTreeMap<Uuid, RowAlternateSupply>),
    Symbol(Box<Symbol>),
    Footprint(Box<Footprint>),
    Sim(Box<SimModel>),
    /// `partial`: a file could not be read, so a symbol that is not listed
    /// may still be there.
    Symbols {
        found: Vec<PrimitiveSummary>,
        partial: bool,
    },
    Footprints(Vec<PrimitiveSummary>),
    Sims(Vec<PrimitiveSummary>),
    Classes(Vec<ClassEntry>),
    Uncommitted(Option<UncommittedChanges>),
    HeldBack(Vec<HeldBackFile>),
    HeldStamp(Option<crate::DiskStamp>),
}

/// A row of a library, by its table.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RowAt {
    pub table: String,
    pub row: RowId,
}

/// One change. A path is relative to the library's folder.
#[derive(Debug)]
pub enum LibraryChange {
    InsertRow {
        table: String,
        row: Box<ComponentRow>,
    },
    /// Replace a row still at the revision `row` was read at. `assets` are
    /// files already in the library's folder, committed with it.
    UpdateRow {
        table: String,
        row: Box<ComponentRow>,
        assets: Vec<String>,
    },
    DeleteRow {
        at: RowAt,
        base: Option<u64>,
    },
    /// A row with the one symbol and the one footprint it binds.
    InsertPart {
        table: String,
        row: Box<ComponentRow>,
        symbol: Box<SymbolFile>,
        footprint: Box<FootprintFile>,
    },
    CreateTable(String),
    RenameTable {
        from: String,
        to: String,
    },
    DeleteTable(String),
    SaveSymbol(Box<Symbol>),
    SaveSim(Box<SimModel>),
    /// Add the picture files symbols name, before the symbols themselves. One
    /// already there with the same bytes is left as it is; one that holds
    /// other bytes refuses them all with [`LibraryError::Conflict`].
    StorePictures(Vec<PictureFile>),
    /// Replace the file at `path` while it still holds `read` (`None`: while
    /// it does not exist). A file that changed is not written; its bytes come
    /// back, to be merged and sent again.
    ReplaceFile {
        path: PathBuf,
        read: Option<Vec<u8>>,
        bytes: Vec<u8>,
    },
    /// Move the rows bound to the saved primitives onto their new versions.
    Cascade(Vec<PrimitiveSave>),
    /// Commit a file already written.
    CommitFile(PathBuf),
    /// Commit every saved change no commit holds.
    CommitPending,
}

#[non_exhaustive]
#[derive(Debug, PartialEq, Eq)]
pub enum LibraryWritten {
    Done,
    /// A row's new revision, where the library counts them.
    Row(Option<u64>),
    /// The file holds `current` now, not what the caller read. Nothing was
    /// written.
    FileChanged {
        current: Option<Vec<u8>>,
    },
    Cascaded(CascadeReport),
    Committed(CommitOutcome),
}

/// What to do with a row's edit lock. A lock belongs to the subject of the
/// scope that took it: another one's ask about it is refused with
/// [`LibraryError::Unauthorized`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockAsk {
    Take(RowAt),
    /// Keep it alive; the adapter asks the server only when it is due.
    Renew(RowAt),
    /// Give it up with the row's next write, in the server's one step.
    ReleaseWithNextWrite(RowAt),
    Release(RowAt),
    /// Hold the row for one job that reads it and writes it, whoever holds it
    /// open here: under a lock already held, or one taken for the job. It is
    /// not renewed, and it is no editor's lock.
    TakeForWrite(RowAt),
    /// End what [`Self::TakeForWrite`] took. A lock it found held stays.
    ReleaseAfterWrite(RowAt),
    /// Every live row lock of the library.
    List,
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockAnswer {
    Held,
    /// To [`LockAsk::TakeForWrite`]: this host held the row before the ask.
    AlreadyHeld,
    /// To [`LockAsk::TakeForWrite`]: the server read the row as missing, so
    /// there is no lock to take and the row is written as it is.
    NotThereYet,
    /// Another user holds the row.
    HeldBy {
        holder: String,
    },
    /// Given up, or marked to be with the next write.
    Released,
    Listed(Vec<HeldRow>),
}

/// A locked row and who holds it. The lock's id never leaves the adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRow {
    pub at: RowAt,
    pub holder: String,
    pub mine: bool,
}

#[non_exhaustive]
#[derive(Debug)]
pub enum LibraryAnswer {
    Mounted(Box<MountedLibrary>),
    /// `held_back`: left out by a commit no earlier answer told of (its
    /// change failed after it).
    Released {
        held_back: Vec<HeldBackFile>,
    },
    Read(Vec<Result<LibraryReply, LibraryError>>),
    /// `held_back`: files the commits of this change had to leave out.
    Written {
        written: LibraryWritten,
        held_back: Vec<HeldBackFile>,
    },
    Relocated,
    Lock(LockAnswer),
}
