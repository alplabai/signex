//! Edit locks of the Component rows open from a library server (#3425).
//!
//! Opening a row of a Database library takes its edit lock for as long as the
//! editor tab is open; a timer renews it, and closing the tab gives it up. All
//! network IO runs on the blocking pool ([`open`], [`tick`], [`release`]); this
//! file is the state they report into, so `update` only moves values and the
//! view reads [`EditLocks::blocked`].
//!
//! The flow, with who runs what:
//!
//! * open: [`open::open_task`] takes the lock and reads the row; a refused
//!   lock opens the row blocked ([`Block::Refused`]).
//! * tick: [`tick::subscription`] fires while a lock is held; each due lock is
//!   renewed on the pool. A lock lost to another user is [`Block::Lost`]: the
//!   draft stays, Save is off.
//! * save: the write funnel sends the lock; a final save asks the server to
//!   release it with the write ([`EditLocks::begin_final_save`]).
//! * marks: after a refresh, [`marks::list_task`] lists the library's live
//!   locks in one request; the Library Browser marks the rows another user
//!   holds ([`EditLocks::holders`], #3437).
//! * close: after every update, [`EditLocks::retire`] hands each lock whose tab
//!   is gone to [`release::release_task`]; quit releases the rest best-effort.

pub mod marks;
#[cfg(test)]
mod marks_tests;
mod messages;
pub mod open;
pub mod release;
pub mod tick;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use signex_library::adapters::database::{
    DatabaseAdapter, ListedLock, LockTarget, RowLock, RowLockSession,
};

use crate::library::state::EditorAddress;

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

/// A lock session a row editor holds, with the adapter that releases it.
#[derive(Debug, Clone)]
pub struct Held {
    adapter: Arc<DatabaseAdapter>,
    session: Arc<Mutex<RowLockSession>>,
    /// The lock as taken. Only its target is read, to ask for a release with
    /// the next save without waiting for a renew that holds the session.
    lock: RowLock,
}

impl Held {
    pub(crate) fn new(adapter: Arc<DatabaseAdapter>, session: RowLockSession) -> Self {
        let lock = session.lock().clone();
        Self {
            adapter,
            session: Arc::new(Mutex::new(session)),
            lock,
        }
    }

    /// Release the lock. Blocking IO. A lost lock has nothing to release, and
    /// a renew still running is waited for.
    pub(crate) fn release(&self) -> Result<(), signex_library::LibraryError> {
        let lock = {
            let session = lock_session(&self.session);
            if session.is_lost() {
                return Ok(());
            }
            session.lock().clone()
        };
        self.adapter.release_lock(&lock)
    }
}

/// Lock the session; a renew that panicked leaves it usable.
pub(crate) fn lock_session(session: &Mutex<RowLockSession>) -> MutexGuard<'_, RowLockSession> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lock state of the open rows of Database libraries, by address.
#[derive(Debug, Default)]
pub struct EditLocks {
    held: HashMap<EditorAddress, Entry>,
    blocked: HashMap<EditorAddress, Block>,
    /// Rows whose open (lock and read) is still on the pool.
    opening: HashSet<EditorAddress>,
    /// The rows other users hold, by library path: the Library Browser's lock
    /// icons (#3437). Replaced by every list; never persisted.
    marks: HashMap<PathBuf, RowHolders>,
    /// The newest list asked for per library; an older reply is dropped.
    lists_asked: HashMap<PathBuf, u64>,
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
        result: Result<Vec<ListedLock>, String>,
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

    /// Start opening `address`; `false` when an open of it is already running.
    pub(crate) fn begin_open(&mut self, address: &EditorAddress) -> bool {
        self.opening.insert(address.clone())
    }

    pub(crate) fn end_open(&mut self, address: &EditorAddress) {
        self.opening.remove(address);
    }

    /// Keep the session of the row just opened.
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
    pub(crate) fn due(&mut self) -> Vec<(EditorAddress, Arc<Mutex<RowLockSession>>)> {
        self.held
            .iter_mut()
            .filter(|(_, entry)| !entry.renewing && !entry.final_save)
            .map(|(address, entry)| {
                entry.renewing = true;
                (address.clone(), Arc::clone(&entry.held.session))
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

    /// The final save of the row starts: ask the server to release the lock
    /// with it and stop renewing.
    pub(crate) fn begin_final_save(&mut self, address: &EditorAddress) {
        let Some(entry) = self.held.get_mut(address) else {
            return;
        };
        entry.final_save = true;
        entry
            .held
            .adapter
            .release_lock_with_next_save(&entry.held.lock);
    }

    /// A save of the row finished. After the final save the server released
    /// the lock, so the session is dropped; after a failed one renewing goes on
    /// (the adapter still asks the next save to release, and a renew that finds
    /// the lock gone takes it again).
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

    /// No lock is held and no row is blocked.
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty() && self.blocked.is_empty()
    }

    /// Every row with a held lock or a block.
    pub(crate) fn addresses(&self) -> Vec<EditorAddress> {
        self.held
            .keys()
            .chain(self.blocked.keys())
            .cloned()
            .collect()
    }

    /// Forget the rows in `gone` (their editors closed) and take their
    /// sessions, for release.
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

    /// Take every session, for release at quit.
    pub(crate) fn take_all(&mut self) -> Vec<Held> {
        self.blocked.clear();
        self.held.drain().map(|(_, entry)| entry.held).collect()
    }
}

/// The lock target of the row at `address`.
pub(crate) fn target_of(address: &EditorAddress) -> LockTarget {
    LockTarget::row(&address.table, address.row_id.as_uuid())
}
