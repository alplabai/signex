//! The bookkeeping of the saves that write through the document store
//! (write-ledger.md, Stage C): which store writes have not answered, the one
//! save queued behind each, the files whose last store write was lost, and
//! the saves that wait for their project's bind. Plain data on the update
//! thread; the queued save's barrier token is counted in the ledger.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_types::path_key::order_key;

use super::{DocumentSaves, InFlight, relock};
use crate::persist::ContentHash;

/// One save asked: the spelling it was asked under and who asked.
pub type AskedSave = (PathBuf, Subject);

/// See the module documentation.
#[derive(Default)]
pub(super) struct PortSaves {
    /// Store writes not yet answered, per ledger key: `true` once overdue.
    writing: HashMap<String, bool>,
    /// The save queued behind each of them, per ledger key. It holds a
    /// barrier token and a `saving` registration from its queueing.
    queued: HashMap<String, AskedSave>,
    /// Files whose last store write was lost, per ledger key: the hash of
    /// the bytes it carried. The next save reads the file first.
    lost: HashMap<String, ContentHash>,
    /// Saves asked while their project's bind runs.
    after_bind: Vec<AskedSave>,
}

/// How a store write that ended leaves the save queued behind it.
#[derive(Debug, PartialEq, Eq)]
pub enum QueuedAfter {
    /// Nothing was queued.
    None,
    /// The write answered: the queued save runs now, checked again.
    Runs(AskedSave),
    /// The write was lost or overdue: the queued save is refused.
    Refused(AskedSave),
}

impl DocumentSaves {
    /// A store write of `path` was handed to its worker.
    pub fn store_write_started(&mut self, path: &Path) {
        self.port.writing.insert(order_key(path), false);
    }

    /// Whether a store write of `path`'s file has not answered yet.
    pub fn is_store_writing(&self, path: &Path) -> bool {
        self.port.writing.contains_key(&order_key(path))
    }

    /// Whether the store write of `path`'s file is past its deadline.
    pub fn is_store_write_overdue(&self, path: &Path) -> bool {
        self.port.writing.get(&order_key(path)) == Some(&true)
    }

    /// The store write of `path` passed its deadline: it keeps everything it
    /// holds, and the save queued behind it is refused (released here).
    pub fn store_write_overdue(&mut self, path: &Path) -> Option<AskedSave> {
        let key = order_key(path);
        let writing = self.port.writing.get_mut(&key)?;
        *writing = true;
        self.release_queued(&key)
    }

    /// The store write of `path` answered, its write code ended. `lost` is
    /// the hash of its bytes when its answer was lost. The queued save is
    /// released here either way; the caller runs or refuses it.
    pub fn store_write_ended(&mut self, path: &Path, lost: Option<ContentHash>) -> QueuedAfter {
        let key = order_key(path);
        let overdue = self.port.writing.remove(&key) == Some(true);
        if let Some(hash) = lost {
            self.port.lost.insert(key.clone(), hash);
        }
        match self.release_queued(&key) {
            None => QueuedAfter::None,
            Some(asked) if lost.is_some() || overdue => QueuedAfter::Refused(asked),
            Some(asked) => QueuedAfter::Runs(asked),
        }
    }

    /// Queue `asked` behind the store write of its file: it takes its
    /// barrier token and its `saving` registration now. A save already
    /// queued there stands for it: it encodes the sheet when it runs.
    pub fn queue_behind_store_write(&mut self, asked: AskedSave) {
        let key = order_key(&asked.0);
        if self.port.queued.contains_key(&key) {
            return;
        }
        *self.saving.entry(key.clone()).or_default() += 1;
        *relock(&self.ledger.in_flight) += 1;
        self.port.queued.insert(key, asked);
    }

    /// Release the save queued under `key`: its token and registration.
    fn release_queued(&mut self, key: &str) -> Option<AskedSave> {
        let asked = self.port.queued.remove(key)?;
        drop(InFlight(Arc::clone(&self.ledger)));
        self.finish(&asked.0);
        Some(asked)
    }

    /// The hash of the bytes the lost store write of `path` carried, while
    /// no read has verified the file since.
    pub fn lost_store_write(&self, path: &Path) -> Option<ContentHash> {
        self.port.lost.get(&order_key(path)).copied()
    }

    /// A read verified `path`'s file after its lost store write.
    pub fn store_write_verified(&mut self, path: &Path) {
        self.port.lost.remove(&order_key(path));
    }

    /// Keep `asked` until its project's bind answers.
    pub fn wait_for_bind(&mut self, asked: AskedSave) {
        if !self
            .port
            .after_bind
            .iter()
            .any(|(path, _)| *path == asked.0)
        {
            self.port.after_bind.push(asked);
        }
    }

    /// Every save waiting for a bind; one whose bind still runs waits again.
    pub fn take_after_bind(&mut self) -> Vec<AskedSave> {
        std::mem::take(&mut self.port.after_bind)
    }
}
