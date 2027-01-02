//! The block diagram tab's sync check status (#3179, mockup row 171): what
//! the last check of an open diagram against its sheet hierarchy found.
//! Adapter view state, outside the application core (ADR-0006 H7). Pure
//! data and pure rules.

use signex_i18n_ids::Translatable;
use signex_types::block_diagram::{DerivedDiagram, DiagramChange};

use crate::app::command::queries::ReadHold;

/// Whether the open diagram matches its sheet hierarchy (#3179, mockup row
/// 171), as the last check found it. A check runs on open, on tab focus,
/// after a sheet save or a folder probe that saw a change, and after a
/// Re-sync; never on an unsaved keystroke. It reads the hierarchy off the
/// update thread and regenerates a copy of the diagram, so it never
/// changes the diagram or its history.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncStatus {
    /// The newest check started; the answer of an older one is dropped.
    /// Drawn from one counter for every diagram that outlives the tab
    /// (`DocumentViewState::block_diagram_checks`), so a check started
    /// before a close never lands on the reopened tab.
    pub generation: u64,
    /// A check is running.
    pub checking: bool,
    /// The tab's own Re-sync is running: set when its run starts and
    /// cleared when it lands, so the empty-state line waits for the fill.
    pub resyncing: bool,
    /// What the hierarchy holds, as the last check read it, the parts the
    /// linked blocks list included (#3384). Read-only view state: nothing
    /// of it is saved in the `.snxblk`.
    pub derived: Option<Box<DerivedDiagram>>,
    /// The changes a Re-sync would make, as the last check found them.
    pub changes: Vec<DiagramChange>,
    /// The state of the project the running check reads (#4445).
    pub(crate) reading: Option<Box<ReadHold>>,
    /// The state `changes` were read in. A Re-sync merges them only while
    /// the project is in it: the person has not seen any others.
    pub(crate) listed_from: Option<Box<ReadHold>>,
    /// Why the last check did not run.
    pub refused: Option<Translatable>,
    /// Show changes: the banner lists each change.
    pub expanded: bool,
    /// The change a click on its amber connection named (#3227): its line in
    /// the banner is marked. Dropped when the next check lands.
    pub focused: Option<usize>,
}

/// The id of the banner's scrollable list of changes.
pub const CHANGES_LIST_ID: &str = "block-diagram-sync-changes";

/// How far down the banner's list line `index` of `count` sits, for the
/// scroll that brings it into view (every line is one text line tall).
pub fn list_offset(index: usize, count: usize) -> f32 {
    if count < 2 {
        0.0
    } else {
        index.min(count - 1) as f32 / (count - 1) as f32
    }
}

/// What one check found.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncFound {
    pub derived: DerivedDiagram,
    pub changes: Vec<DiagramChange>,
}

/// The status line a check leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    /// No check has landed yet.
    Unknown,
    /// The diagram matches its hierarchy.
    InSync { sheets: usize, connections: usize },
    /// A Re-sync would make `changes` changes.
    OutOfSync { changes: usize },
    /// The last check could not read the hierarchy.
    NotChecked,
}

impl SyncStatus {
    /// Start check `generation`, newer than any started before it.
    pub fn begin(&mut self, generation: u64) -> u64 {
        self.generation = generation;
        self.checking = true;
        self.generation
    }

    /// Take the answer of check `generation`. `false`, and nothing taken,
    /// when a newer check started since.
    pub fn land(&mut self, generation: u64, found: Result<SyncFound, Translatable>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.checking = false;
        self.focused = None;
        self.listed_from = self.reading.take();
        match found {
            Ok(found) => {
                self.derived = Some(Box::new(found.derived));
                self.changes = found.changes;
                self.refused = None;
            }
            Err(why) => {
                self.derived = None;
                self.changes.clear();
                self.refused = Some(why);
            }
        }
        if self.changes.is_empty() {
            self.expanded = false;
        }
        true
    }

    /// The status the toolbar shows.
    pub fn state(&self) -> SyncState {
        if self.refused.is_some() {
            return SyncState::NotChecked;
        }
        let Some(derived) = &self.derived else {
            return SyncState::Unknown;
        };
        if self.changes.is_empty() {
            SyncState::InSync {
                sheets: derived.blocks.len(),
                connections: derived.connections.len(),
            }
        } else {
            SyncState::OutOfSync {
                changes: self.changes.len(),
            }
        }
    }
}
