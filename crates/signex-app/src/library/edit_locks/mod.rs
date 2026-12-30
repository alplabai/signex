//! Edit locks of the Component rows open from a library server (#3425).
//!
//! Opening a row of a Database library takes its edit lock for as long as the
//! editor tab is open; a timer renews it, and closing the tab gives it up. The
//! library store holds the locks and does the network IO, asked on the blocking
//! pool ([`open`], [`tick`], [`release`]); this file is the state they report
//! into, so `update` only moves values and the view reads
//! [`EditLocks::blocked`]. Each lock is asked for as the subject that took it.
//!
//! The flow, with who runs what:
//!
//! * open: [`open::open_task`] takes the lock and reads the row; a refused
//!   lock opens the row blocked ([`Block::Refused`]).
//! * tick: [`tick::subscription`] fires while a lock is held; each due lock is
//!   renewed on the pool. A lock lost to another user is [`Block::Lost`]: the
//!   draft stays, Save is off.
//! * save: a write goes under the lock; a final save asks the server to
//!   release it with the write ([`EditLocks::begin_final_save`]).
//! * marks: after a refresh, [`marks::list_task`] lists the library's live
//!   locks in one request; the Library Browser marks the rows another user
//!   holds ([`EditLocks::holders`], #3437).
//! * close: after every update, [`EditLocks::retire`] hands each lock whose tab
//!   is gone to [`release::release_task`]; quit releases the rest best-effort.
//!   A library that closes gives its locks up first
//!   (`LibraryState::give_up_locks`): the store keeps it open until each
//!   release landed.

pub mod marks;
#[cfg(test)]
mod marks_tests;
mod messages;
pub mod open;
pub mod release;
pub mod tick;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_io::StoreKey;
use signex_library::LibraryError;
use signex_library::ports::{HeldRow, LockAsk, RowAt};

use crate::library::access::{LibraryAccess, OpenAt};
use crate::library::state::EditorAddress;
use crate::library::writes::{Turn, WriteGate, row_label};

pub use marks::RowHolders;
pub use messages::{OpenedRow, RowLockMsg};
pub use open::OpenLock;
pub use tick::TickOutcome;

/// Why a row editor may not save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Another user held the row when the editor opened: it is read-only.
    Refused { holder: String },
    /// The lock was lost while editing: the draft is kept, Save is off.
    Lost { holder: String },
}

impl Block {
    pub fn holder(&self) -> &str {
        match self {
            Self::Refused { holder } | Self::Lost { holder } => holder,
        }
    }
}

/// A lock a row editor holds: on which row, in which library, and who took
/// it. The lock itself stays in the library store.
#[derive(Debug, Clone)]
pub struct Held {
    at: OpenAt,
    row: RowAt,
    taken_by: Subject,
}

impl Held {
    /// The lock `taken_by` takes on the row at `address` of the library open
    /// at `at`.
    pub(crate) fn new(at: OpenAt, address: &EditorAddress, taken_by: Subject) -> Self {
        let row = RowAt {
            table: address.table.clone(),
            row: address.row_id,
        };
        Self { at, row, taken_by }
    }

    pub(crate) fn at(&self) -> &OpenAt {
        &self.at
    }

    pub(crate) fn row(&self) -> &RowAt {
        &self.row
    }

    pub(crate) fn taken_by(&self) -> &Subject {
        &self.taken_by
    }

    /// What the lock is on, for a Messages line. Never the lock id.
    pub(crate) fn label(&self) -> String {
        row_label(&self.row)
    }
}

/// The way to a lock, as the subject that took it.
pub(crate) struct TakerAccess {
    pub held: Held,
    pub library: LibraryAccess,
}

impl TakerAccess {
    /// Release the lock. Waits for the server, and for a renew still running.
    pub(crate) fn release(&self) -> Result<(), LibraryError> {
        (self.library)
            .lock(LockAsk::Release(self.held.row.clone()))
            .map(drop)
    }

    /// Ask the server to release the lock with the row's next save. Sends
    /// nothing.
    pub(crate) fn release_with_next_save(&self) -> Result<(), LibraryError> {
        (self.library)
            .lock(LockAsk::ReleaseWithNextWrite(self.held.row.clone()))
            .map(drop)
    }
}

/// The lock state of the open rows of Database libraries, by address.
#[derive(Debug, Default)]
pub struct EditLocks {
    held: HashMap<EditorAddress, Entry>,
    /// Locks given up whose release has not started yet.
    leaving: Vec<Held>,
    blocked: HashMap<EditorAddress, Block>,
    /// Rows whose open (lock and read) is still on the pool.
    opening: HashSet<EditorAddress>,
    /// The rows other users hold, by library path: the Library Browser's lock
    /// icons (#3437). Replaced by every list; never persisted.
    marks: HashMap<PathBuf, RowHolders>,
    /// The newest list asked for per library; an older reply is dropped.
    lists_asked: HashMap<PathBuf, u64>,
    /// The order of the opens and releases under way, per row.
    order: HashMap<(StoreKey, RowAt), Arc<WriteGate>>,
}

#[derive(Debug)]
struct Entry {
    held: Held,
    /// A renew is on the pool; the next timer tick leaves this lock alone.
    renewing: bool,
    /// The save that ends this lock is running.
    final_save: bool,
}

impl EditLocks {
    /// Why the row at `address` may not save, if it may not.
    pub fn blocked(&self, address: &EditorAddress) -> Option<&Block> {
        self.blocked.get(address)
    }

    /// The rows of the library at `path` that another user holds, as of the
    /// last list; `None` before the first one.
    pub fn holders(&self, path: &Path) -> Option<&RowHolders> {
        self.marks.get(path)
    }

    /// A list of the locks of `path` starts; the number to hand back to
    /// [`EditLocks::listed`].
    pub(crate) fn begin_list(&mut self, path: &Path) -> u64 {
        let asked = self.lists_asked.entry(path.to_path_buf()).or_insert(0);
        *asked += 1;
        *asked
    }

    /// A list came back. One overtaken by a newer list is dropped. A list that
    /// failed clears the marks (an unknown holder is not shown) and returns
    /// why, for the log.
    pub(crate) fn listed(
        &mut self,
        path: &Path,
        generation: u64,
        result: Result<Vec<HeldRow>, String>,
    ) -> Result<(), String> {
        if self.lists_asked.get(path) != Some(&generation) {
            return Ok(());
        }
        match result {
            Ok(locks) => {
                self.marks
                    .insert(path.to_path_buf(), RowHolders::from_listed(locks));
                Ok(())
            }
            Err(why) => {
                self.marks.remove(path);
                Err(why)
            }
        }
    }

    /// Whether a lock is held: the renew timer runs only then.
    pub fn is_ticking(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn is_held(&self, address: &EditorAddress) -> bool {
        self.held.contains_key(address)
    }

    /// The next place in the order of the row of `held`. A row opened again
    /// while its last lock is still being given up takes the lock once that is
    /// over, whoever held it.
    pub(crate) fn next_turn(&mut self, held: &Held) -> Turn {
        self.order.retain(|_, gate| gate.pending() > 0);
        let row = (held.at.key().clone(), held.row.clone());
        WriteGate::lock_turn(self.order.entry(row).or_default())
    }

    /// Start opening `address`; `false` when an open of it is already running.
    pub(crate) fn begin_open(&mut self, address: &EditorAddress) -> bool {
        self.opening.insert(address.clone())
    }

    pub(crate) fn end_open(&mut self, address: &EditorAddress) {
        self.opening.remove(address);
    }

    /// The lock the editor at `address` holds.
    pub(crate) fn held(&self, address: &EditorAddress) -> Option<&Held> {
        self.held.get(address).map(|entry| &entry.held)
    }

    /// Keep the lock of the row just opened.
    pub(crate) fn hold(&mut self, address: EditorAddress, held: Held) {
        self.blocked.remove(&address);
        self.held.insert(
            address,
            Entry {
                held,
                renewing: false,
                final_save: false,
            },
        );
    }

    /// The row opened blocked (another user holds it).
    pub(crate) fn block(&mut self, address: EditorAddress, block: Block) {
        self.held.remove(&address);
        self.blocked.insert(address, block);
    }

    /// The locks due for a renew now, each marked as renewing.
    pub(crate) fn due(&mut self) -> Vec<(EditorAddress, Held)> {
        self.held
            .iter_mut()
            .filter(|(_, entry)| !entry.renewing && !entry.final_save)
            .map(|(address, entry)| {
                entry.renewing = true;
                (address.clone(), entry.held.clone())
            })
            .collect()
    }

    /// A renew finished. `Some(holder)` when the lock is lost to that user.
    pub(crate) fn renewed(
        &mut self,
        address: &EditorAddress,
        outcome: &TickOutcome,
    ) -> Option<String> {
        let entry = self.held.get_mut(address)?;
        entry.renewing = false;
        let TickOutcome::Lost { holder } = outcome else {
            return None;
        };
        self.held.remove(address);
        self.blocked.insert(
            address.clone(),
            Block::Lost {
                holder: holder.clone(),
            },
        );
        Some(holder.clone())
    }

    /// The final save of the row starts, which the server was asked to release
    /// the lock with ([`TakerAccess::release_with_next_save`]): stop renewing.
    pub(crate) fn begin_final_save(&mut self, address: &EditorAddress) {
        if let Some(entry) = self.held.get_mut(address) {
            entry.final_save = true;
        }
    }

    /// A save of the row finished. After the final save the server released
    /// the lock, so it is forgotten; after a failed one renewing goes on (the
    /// next save still asks for the release).
    pub(crate) fn saved(&mut self, address: &EditorAddress, written: bool) {
        let Some(entry) = self.held.get_mut(address) else {
            return;
        };
        if !entry.final_save {
            return;
        }
        if written {
            self.held.remove(address);
        } else {
            entry.final_save = false;
        }
    }

    /// No lock is held or being given up, and no row is blocked.
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty() && self.blocked.is_empty() && self.leaving.is_empty()
    }

    /// Every row with a held lock or a block.
    pub(crate) fn addresses(&self) -> Vec<EditorAddress> {
        self.held
            .keys()
            .chain(self.blocked.keys())
            .cloned()
            .collect()
    }

    /// The rows of the library at `root` with a held lock.
    pub(crate) fn held_in(&self, root: &Path) -> Vec<EditorAddress> {
        self.held
            .keys()
            .filter(|address| address.library_path == root)
            .cloned()
            .collect()
    }

    /// `held` waits for its release to start.
    pub(crate) fn leave(&mut self, held: Held) {
        self.leaving.push(held);
    }

    /// The locks whose release starts now.
    pub(crate) fn take_leaving(&mut self) -> Vec<Held> {
        std::mem::take(&mut self.leaving)
    }

    /// Forget the rows in `gone` (their editors closed) and take their
    /// locks, for release.
    pub(crate) fn retire(&mut self, gone: &[EditorAddress]) -> Vec<Held> {
        let mut released = Vec::new();
        for address in gone {
            self.blocked.remove(address);
            if let Some(entry) = self.held.remove(address) {
                released.push(entry.held);
            }
        }
        released
    }

    /// Take every lock, for release at quit.
    pub(crate) fn take_all(&mut self) -> Vec<Held> {
        self.blocked.clear();
        let mut all = self.take_leaving();
        all.extend(self.held.drain().map(|(_, entry)| entry.held));
        all
    }
}
