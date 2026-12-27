//! The net names a lane of a timing diagram may link to, as the core keeps
//! them (#3522, #3626): those of each open sheet by its engine revision, and
//! those of the closed project sheets as a task read them. What still waits
//! for a read says whether the names are complete. `state/lane_nets.rs`
//! holds the only writes; `timing/closed_nets_sync.rs` reads the files.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_net::sheet_lane_nets;
use signex_types::schematic::SchematicSheet;

use crate::app::core::file_stamp::FileStamp;
use crate::app::core::project_id::ProjectId;

/// The lane nets of every sheet in scope.
#[derive(Debug, Default)]
pub(crate) struct LaneNets {
    /// `signex_net::sheet_lane_nets` of each open sheet, by the engine
    /// revision it was read at: building a sheet's netlist on every update
    /// would cost what the panel and the probe ask for many times over.
    pub(crate) open: HashMap<PathBuf, (u64, Arc<Vec<String>>)>,
    /// The nets of the closed project sheets, read in tasks (#3626).
    pub(crate) closed: ClosedLaneNets,
}

/// What one read of a closed sheet found.
#[derive(Debug, Clone, PartialEq)]
pub enum ClosedSheetRead {
    /// `signex_net::sheet_lane_nets` of the sheet, and its child
    /// references as written.
    Sheet {
        nets: Arc<Vec<String>>,
        children: Arc<Vec<String>>,
    },
    /// No file there: no nets, as ERC sees it.
    Absent,
    /// The file is there but does not read: its nets stay unknown, so the
    /// scope stays not checked (ERC says why).
    Unreadable,
}

impl ClosedSheetRead {
    /// What `sheet`, read from disk, gives the scope.
    pub(crate) fn of(sheet: &SchematicSheet) -> Self {
        let refs = sheet.child_sheets.iter().map(|c| c.filename.clone());
        Self::Sheet {
            nets: Arc::new(sheet_lane_nets(sheet)),
            children: Arc::new(refs.collect()),
        }
    }
}

/// One closed sheet as it was read.
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedSheetNets {
    /// How the file looked just before it was read; `None`: not stated.
    pub(crate) stamp: Option<FileStamp>,
    pub(crate) read: ClosedSheetRead,
}

impl ClosedSheetNets {
    /// Whether the disk poll stats this sheet: not an unreadable one, which
    /// has no stamp and would read as changed on every tick; a save, a
    /// reopen or a checkout reads it again.
    pub(crate) fn is_polled(&self) -> bool {
        self.read != ClosedSheetRead::Unreadable
    }
}

/// A sheet read: its path, the token its read started with, what was read.
pub type LandedSheet = (PathBuf, u64, ClosedSheetNets);

/// A read sheet whose file changed, with the stamp it was read under.
pub type ChangedSheet = (PathBuf, Option<FileStamp>);

/// The closed sheets read for the lane scope, by lexically normalised
/// path, and the reads in flight, each by the token it was started with.
#[derive(Debug, Default)]
pub(crate) struct ClosedLaneNets {
    pub(crate) read: HashMap<PathBuf, ClosedSheetNets>,
    pub(crate) reading: HashMap<PathBuf, u64>,
    next_token: u64,
    /// A stat of the read sheets is out (the disk poll).
    pub(crate) polling: bool,
    /// Each project's walk, with the `scope_key` it was made under.
    pub(crate) walks: HashMap<ProjectId, (u64, Arc<ProjectWalk>)>,
    /// The `scope_key` of the last sync: an update that leaves it starts
    /// nothing and walks nothing.
    pub(crate) synced: Option<u64>,
    /// Moves with every read kept or dropped.
    revision: u64,
}

impl ClosedLaneNets {
    /// Moves whenever the known nets change: the lit lanes depend on it.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether `path` is read or being read.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.read.contains_key(path) || self.reading.contains_key(path)
    }

    /// Start a read of `path`; its token.
    pub(crate) fn start(&mut self, path: PathBuf) -> u64 {
        self.next_token += 1;
        self.reading.insert(path, self.next_token);
        self.next_token
    }

    /// Keep `nets` for `path` when it is the newest read started for it.
    pub(crate) fn land(&mut self, path: &Path, token: u64, nets: ClosedSheetNets) {
        if self.reading.get(path) != Some(&token) {
            return;
        }
        self.reading.remove(path);
        self.read.insert(path.to_path_buf(), nets);
        self.revision += 1;
    }

    /// Drop the read of `path` and any read of it in flight.
    pub(crate) fn forget(&mut self, path: &Path) {
        let had = self.read.remove(path).is_some();
        if self.reading.remove(path).is_some() || had {
            self.revision += 1;
        }
    }

    /// Drop every read, and every read in flight.
    pub(crate) fn clear(&mut self) {
        if !self.read.is_empty() || !self.reading.is_empty() {
            self.revision += 1;
        }
        self.read.clear();
        self.reading.clear();
        self.walks.clear();
        self.polling = false;
        self.synced = None;
    }

    /// Keep only the reads of `reached`.
    pub(crate) fn keep_only(&mut self, reached: &HashSet<PathBuf>) {
        let before = (self.read.len(), self.reading.len());
        self.read.retain(|path, _| reached.contains(path));
        self.reading.retain(|path, _| reached.contains(path));
        if (self.read.len(), self.reading.len()) != before {
            self.revision += 1;
        }
    }
}

/// The closed sheets of one project as the lane scope sees them.
#[derive(Debug, Default)]
pub(crate) struct ClosedScope {
    /// Each closed sheet read, with its nets.
    pub(crate) sheets: Vec<(PathBuf, Arc<Vec<String>>)>,
    /// Every closed sheet the walk reached, read or not.
    pub(crate) reached: Vec<PathBuf>,
    /// How many reached sheets have no nets known: not read yet, or
    /// unreadable.
    pub(crate) unread: usize,
}

impl ClosedScope {
    /// The net names of the closed sheets read.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.sheets.iter().flat_map(|(_, nets)| nets.iter())
    }
}

/// One project's sheets as the lane scope sees them: the open ones it
/// owns, and its closed ones.
#[derive(Debug, Default)]
pub(crate) struct ProjectWalk {
    pub(crate) open: Vec<PathBuf>,
    pub(crate) closed: ClosedScope,
}
