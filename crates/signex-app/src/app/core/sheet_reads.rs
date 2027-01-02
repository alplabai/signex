//! What one query or edit probed and read of a project's sheets and board so
//! far. What is still wanted and what an answer takes depend on the open
//! documents, and are worked out in `state/reads/sheets.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n_ids::Translatable;
use signex_types::path_key::CaseFold;
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use crate::app::core::project::paths::path_key_with;
use crate::app::core::unread_reason::UnreadReason;

/// What the read of a project file for its symbol bodies gave: the bodies,
/// `None` when it holds none.
pub(crate) type BodiesRead = Result<Option<Arc<ProjectLibSymbols>>, UnreadReason>;

/// Why a board was not read: the word a program reads, and what a person is
/// told, with the reader's own text for a board that does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoardUnread {
    pub(crate) reason: UnreadReason,
    pub(crate) told: String,
}

/// What the read of a board gave.
pub(crate) type BoardRead = Result<Arc<PcbBoard>, BoardUnread>;

/// The project file a sheet names for its symbol bodies, when it was not
/// read, and why.
pub(crate) type UnreadBodies = Option<(PathBuf, UnreadReason)>;

/// What one query probed and read so far. Keys are `path_key_with(path,
/// fold)`, as in the walk, so one file under two spellings is read once.
#[derive(Debug)]
pub(crate) struct SheetReads {
    fold: CaseFold,
    landed: HashMap<String, ReadLanding>,
    /// What the read of each project file named for symbol bodies gave.
    bodies: HashMap<String, BodiesRead>,
    /// The open sheets asked about, and whether the caller may take each.
    probed: HashMap<String, bool>,
    /// The boards read, or why one was not.
    boards: HashMap<String, BoardRead>,
    /// Why the closed sheets were not read at all, for a reader that goes
    /// on without them: the project folder is not bound.
    not_bound: Option<Translatable>,
}

/// What the read of one sheet landed as.
#[derive(Debug, Clone)]
pub(crate) enum ReadLanding {
    Sheet(Arc<SchematicSheet>),
    /// Parsed; its symbol bodies are in the project file named here.
    WaitsForBodies(Arc<SchematicSheet>, PathBuf),
    /// Parsed; its symbol bodies are nowhere.
    WithoutBodies(Arc<SchematicSheet>, UnreadBodies),
    Unread(UnreadReason),
}

impl SheetReads {
    /// Nothing probed or read yet, under the project's key rules `fold`.
    pub(crate) fn new(fold: CaseFold) -> Self {
        Self {
            fold,
            landed: HashMap::new(),
            bodies: HashMap::new(),
            probed: HashMap::new(),
            boards: HashMap::new(),
            not_bound: None,
        }
    }

    /// Whether nothing was probed or read yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.landed.is_empty()
            && self.bodies.is_empty()
            && self.probed.is_empty()
            && self.boards.is_empty()
    }

    pub(crate) fn fold(&self) -> CaseFold {
        self.fold
    }

    pub(crate) fn key(&self, path: &Path) -> String {
        path_key_with(path, self.fold)
    }

    /// Whether the caller may take each of these open sheets.
    pub(crate) fn note_probed(&mut self, probed: impl IntoIterator<Item = (PathBuf, bool)>) {
        for (path, may_take) in probed {
            self.probed.insert(self.key(&path), may_take);
        }
    }

    /// Whether the caller may take the open sheet at `path`; `None` when it
    /// was not asked about yet.
    pub(crate) fn may_take(&self, path: &Path) -> Option<bool> {
        self.probed.get(&self.key(path)).copied()
    }

    /// The read of the board at `path` landed.
    pub(crate) fn land_board(&mut self, path: &Path, read: BoardRead) {
        self.boards.insert(self.key(path), read);
    }

    /// What the read of the board at `path` gave; `None` before it landed.
    pub(crate) fn board(&self, path: &Path) -> Option<&BoardRead> {
        self.boards.get(&self.key(path))
    }

    /// The read of the sheet at `path` landed as `landing`. One that waits for
    /// its symbol bodies takes them once their project file was read.
    pub(crate) fn note_landing(&mut self, path: &Path, landing: ReadLanding) {
        self.landed.insert(self.key(path), landing);
        self.give_bodies();
    }

    /// What the read of the sheet at `path` landed as; `None` before it did.
    pub(crate) fn landing(&self, path: &Path) -> Option<&ReadLanding> {
        self.landed.get(&self.key(path))
    }

    /// The read of the project file at `path` landed.
    pub(crate) fn land_bodies(&mut self, path: &Path, bodies: BodiesRead) {
        self.bodies.insert(self.key(path), bodies);
        self.give_bodies();
    }

    /// Settle every sheet whose project file was read.
    fn give_bodies(&mut self) {
        for landed in self.landed.values_mut() {
            let ReadLanding::WaitsForBodies(sheet, named) = &*landed else {
                continue;
            };
            if let Some(bodies) = self.bodies.get(&path_key_with(named, self.fold)) {
                *landed = with_bodies(sheet, named, bodies);
            }
        }
    }

    /// No closed sheet is read: the project folder is not bound, as `why`
    /// says.
    pub(crate) fn note_not_bound(&mut self, why: Translatable) {
        self.not_bound = Some(why);
    }

    /// Why no closed sheet was read, when the folder is not bound.
    pub(crate) fn not_bound(&self) -> Option<&Translatable> {
        self.not_bound.as_ref()
    }
}

/// `sheet` with the bodies the read of the project file `named` gave.
fn with_bodies(sheet: &Arc<SchematicSheet>, named: &Path, read: &BodiesRead) -> ReadLanding {
    let mut whole = SchematicSheet::clone(sheet);
    let bodies = match read {
        Ok(bodies) => bodies.as_deref(),
        Err(reason) => {
            let file = (named.to_path_buf(), *reason);
            return ReadLanding::WithoutBodies(Arc::clone(sheet), Some(file));
        }
    };
    if bodies.is_some_and(|bodies| bodies.hydrate(&mut whole)) {
        ReadLanding::Sheet(Arc::new(whole))
    } else {
        ReadLanding::WithoutBodies(Arc::clone(sheet), None)
    }
}
