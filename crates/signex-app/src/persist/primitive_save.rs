//! What an off-thread symbol / footprint container save reports back (#859).
//!
//! The UI thread snapshots the editor's container and asks for a write;
//! these types carry the outcome to `update`, which decides from the
//! editor's own dirty flag whether the draft is still unsaved.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_commands::admission::Subject;
use signex_library::{FootprintFile, FpGrid, RowId, SymbolFile};
use uuid::Uuid;

/// The container as the write left it, versions bumped.
#[derive(Debug, Clone)]
pub enum WrittenContainer {
    Symbol(SymbolFile),
    Footprint {
        file: FootprintFile,
        /// The snap grids the file holds now: another window's where the
        /// editor left them alone, so they can differ from `file`'s.
        disk_grids: Vec<FpGrid>,
    },
}

/// A container save that reached disk.
#[derive(Debug, Clone)]
pub struct PrimitiveWritten {
    pub file: WrittenContainer,
    /// The version each primitive was bumped to by the save.
    pub versions: HashMap<Uuid, String>,
    /// Message of the project git commit queued once the file is on disk.
    pub commit_message: String,
    /// The `.snxlib` the write went through: the one that took the commit,
    /// the lock and the cascade. It may not be the mounted library the UI
    /// thread picked (a nested library that is not mounted, or an alias the
    /// worker rejected). `None` when unknown: the mounted owner is assumed.
    pub library: Option<PathBuf>,
    /// Component rows the version cascade moved onto the saved version
    /// (#832); their open Component Previews hold stale content (#1072).
    pub cascaded_rows: Vec<RowId>,
    /// Saved primitives whose rows the cascade could not move and a retry
    /// can: the editor keeps them and the next Save cascades them again.
    pub cascade_owed: Vec<Uuid>,
    /// Rows the cascade moved in the other open libraries (#2004), by
    /// library: their open Component Previews are stale too.
    pub cascaded_elsewhere: Vec<(PathBuf, Vec<RowId>)>,
}

/// A merge that found another writer had changed or removed a primitive the
/// editor changed too (#3197). Nothing was written; the File Changed on Disk
/// card asks. Siblings changed only on disk are not a conflict: they merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimitiveConflict {
    /// The conflicting primitives the editor still holds, by name.
    pub changed: Vec<String>,
    /// The conflicting primitives the editor deleted, named from what it
    /// loaded.
    pub deleted: Vec<String>,
}

impl PrimitiveConflict {
    /// Every conflicting primitive, by name, for the card and Messages.
    pub fn names(&self) -> Vec<String> {
        self.changed.iter().chain(&self.deleted).cloned().collect()
    }
}

/// What a container save did.
#[derive(Debug, Clone)]
pub enum PrimitiveSaveOutcome {
    /// The bytes are on disk. Boxed: the container dwarfs the conflict.
    Written(Box<PrimitiveWritten>),
    /// The same primitive changed on disk: nothing was written (#3197).
    SamePrimitiveChanged(PrimitiveConflict),
}

/// Where a Save As came from: the old path and tab title, to put back if
/// the write fails.
#[derive(Debug, Clone)]
pub struct SaveAsOrigin {
    pub from: PathBuf,
    pub title: Option<String>,
}

/// Outcome of one container save, carried back to `update`.
#[derive(Debug, Clone)]
pub struct PrimitiveSaveDone {
    pub path: PathBuf,
    /// The stamp the editor got when the snapshot was taken; a completion
    /// for an editor since replaced (discarded and reopened, History
    /// restore) leaves the new one alone.
    pub generation: u64,
    pub save_as: Option<SaveAsOrigin>,
    /// Who asked for the save: its project commit goes as that subject.
    pub asked_by: Subject,
    pub result: Result<PrimitiveSaveOutcome, String>,
}
