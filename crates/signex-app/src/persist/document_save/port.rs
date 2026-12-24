//! The bookkeeping of the saves that write through the document store
//! (write-ledger.md, Stage C): which store writes have not answered, the one
//! save queued behind each, the files whose last store write was lost, and
//! the saves that wait for their project's bind. Plain data on the update
//! thread; the queued save's barrier token is counted in the ledger.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_io::OriginClass;
use signex_types::path_key::order_key;

use super::{DocumentSaves, InFlight, relock};
use crate::persist::ContentHash;

/// One save asked: the spelling it was asked under and who asked.
pub type AskedSave = (PathBuf, Subject);

/// What a store found at a file: its content, `None` when nothing was there.
pub type SeenVersion = Option<ContentHash>;

/// See the module documentation.
#[derive(Default)]
pub(super) struct PortSaves {
    /// Store writes not yet answered, per ledger key: `true` once overdue.
    writing: HashMap<String, bool>,
    /// The save queued behind each of them, per ledger key. It holds a
    /// barrier token and a `saving` registration from its queueing, and the
    /// caller's mark of when it was queued.
    queued: HashMap<String, (AskedSave, u64)>,
    /// Files whose last store write was lost, per ledger key: the hash of
    /// the bytes it carried. The next save reads the file first.
    lost: HashMap<String, ContentHash>,
    /// Saves asked while their project's bind runs.
    after_bind: Vec<(AskedSave, Option<PathBuf>)>,
    /// What the last refused save of each file found there, per ledger key:
    /// what the card's Overwrite may replace (write-ledger.md, B4).
    seen: HashMap<String, SeenVersion>,
}

/// How a store write that ended leaves the save queued behind it.
#[derive(Debug, PartialEq, Eq)]
pub enum QueuedAfter {
    /// Nothing was queued.
    None,
    /// The write answered: the queued save runs now, checked again. It still
    /// holds its token and registration, so a rename or quit waiting on the
    /// barrier never sees the gap; the caller hands them over with
    /// [`DocumentSaves::queued_handed_over`] once the save began or was refused.
    /// With the mark it was queued with.
    Runs(AskedSave, u64),
    /// The write was lost or overdue: the queued save is refused.
    Refused(AskedSave),
}

/// `asked` wants a save that already waits for `held`: a person's request
/// makes it the person's; no other request takes a waiting save over.
pub fn run_for_a_person(held: &mut Subject, asked: Subject) {
    if asked.origin() == OriginClass::Person {
        *held = asked;
    }
}

impl DocumentSaves {
    /// A store write of `path` was handed to its worker.
    pub fn store_write_started(&mut self, path: &Path) {
        let key = order_key(path);
        // What an earlier refusal found is settled by this write.
        self.port.seen.remove(&key);
        self.port.writing.insert(key, false);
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
        if lost.is_some() || overdue {
            return self
                .release_queued(&key)
                .map_or(QueuedAfter::None, QueuedAfter::Refused);
        }
        self.port
            .queued
            .remove(&key)
            .map_or(QueuedAfter::None, |(asked, mark)| {
                QueuedAfter::Runs(asked, mark)
            })
    }

    /// The save handed out as [`QueuedAfter::Runs`] began its own job (or
    /// was refused): release the token and registration it held.
    pub fn queued_handed_over(&mut self, path: &Path) {
        self.release_token(path);
    }

    /// Queue `asked` behind the store write of its file: it takes its
    /// barrier token and its `saving` registration now. A save already
    /// queued there stands for it, since it encodes the sheet when it runs;
    /// it runs for the person once a person asked too.
    /// `mark` comes back with it ([`QueuedAfter::Runs`]).
    pub fn queue_behind_store_write(&mut self, asked: AskedSave, mark: u64) {
        let key = order_key(&asked.0);
        if let Some(((_, held), _)) = self.port.queued.get_mut(&key) {
            run_for_a_person(held, asked.1);
            return;
        }
        *self.saving.entry(key.clone()).or_default() += 1;
        *relock(&self.ledger.in_flight) += 1;
        self.port.queued.insert(key, (asked, mark));
    }

    /// Release the save queued under `key`: its token and registration.
    fn release_queued(&mut self, key: &str) -> Option<AskedSave> {
        let (asked, _) = self.port.queued.remove(key)?;
        self.release_token(&asked.0);
        Some(asked)
    }

    /// Release one queued save's token and `saving` registration.
    fn release_token(&mut self, path: &Path) {
        drop(InFlight(Arc::clone(&self.ledger)));
        self.finish(path);
    }

    /// The document at each path `gone` matches was discarded or closed:
    /// its queued save and its wait for a bind are dropped, the queued
    /// save's token released once.
    pub(super) fn forget_port_saves_where(&mut self, gone: &impl Fn(&Path) -> bool) {
        let keys: Vec<String> = (self.port.queued.iter())
            .filter(|(_, ((path, _), _))| gone(path))
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            self.release_queued(&key);
        }
        self.port
            .after_bind
            .retain(|((path, _), from)| !gone(from.as_ref().unwrap_or(path)));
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

    /// Keep `asked` until its project's bind answers; one already waiting
    /// there stands for it, as in [`Self::queue_behind_store_write`].
    pub fn wait_for_bind(&mut self, asked: AskedSave, save_as_from: Option<PathBuf>) {
        let waiting = &mut self.port.after_bind;
        match (waiting.iter_mut()).find(|((path, _), _)| *path == asked.0) {
            Some(((_, held), _)) => run_for_a_person(held, asked.1),
            None => waiting.push((asked, save_as_from)),
        }
    }

    /// Whether a save to `path` waits for its folder's bind.
    pub fn waits_for_bind(&self, path: &Path) -> bool {
        (self.port.after_bind.iter()).any(|((waiting, _), _)| waiting == path)
    }

    /// Whether a store save of `path` is still to end: writing, queued behind
    /// a write, or waiting for a bind. An overdue write no longer counts, so
    /// nothing waits on a store that does not answer.
    pub fn is_store_save_pending(&self, path: &Path) -> bool {
        let key = order_key(path);
        self.port.writing.get(&key) == Some(&false)
            || self.port.queued.contains_key(&key)
            || self.waits_for_bind(path)
    }

    /// A save of `path` was refused: the store found `seen` there.
    pub fn note_seen_version(&mut self, path: &Path, seen: SeenVersion) {
        self.port.seen.insert(order_key(path), seen);
    }

    /// What the last refused save of `path` found there; `None` when no
    /// store save of it was refused so.
    pub fn seen_version(&self, path: &Path) -> Option<SeenVersion> {
        self.port.seen.get(&order_key(path)).copied()
    }

    /// The task writing `path` stopped without an answer: whether it landed
    /// is not known, and the save queued behind it is refused (released
    /// here).
    pub fn store_write_stopped(&mut self, path: &Path) -> Option<AskedSave> {
        let key = order_key(path);
        self.port.writing.remove(&key);
        self.release_queued(&key)
    }

    /// The document at `old` was renamed to `new`: a save waiting for its
    /// bind saves it under the new name.
    pub fn rekey_waiting_saves(&mut self, old: &Path, new: &Path) {
        for ((path, _), from) in &mut self.port.after_bind {
            // A Save As writes another file; only its sheet was renamed.
            let renamed = from.as_mut().unwrap_or(path);
            if renamed == old {
                *renamed = new.to_path_buf();
            }
        }
    }

    /// Every save waiting for a bind; one whose bind still runs waits again.
    pub fn take_after_bind(&mut self) -> Vec<(AskedSave, Option<PathBuf>)> {
        std::mem::take(&mut self.port.after_bind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save waiting for its project's bind follows a rename of its sheet.
    #[test]
    fn a_save_waiting_for_a_bind_follows_a_rename() {
        let mut saves = DocumentSaves::default();
        let agent = Subject::agent(signex_io::ActorId::opaque("agent").expect("an id"));
        saves.wait_for_bind((PathBuf::from("/w/a.snxsch"), agent), None);
        saves.rekey_waiting_saves(Path::new("/w/a.snxsch"), Path::new("/w/b.snxsch"));
        saves.forget_where(|path| path == Path::new("/w/a.snxsch"));
        let waiting = saves.take_after_bind();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].0.0, PathBuf::from("/w/b.snxsch"));
    }

    /// A person who asks for a save an agent queued makes it the person's; an
    /// agent never takes over a person's. The same while a bind is awaited.
    #[test]
    fn a_persons_request_takes_over_an_agents_waiting_save() {
        let id = |name| signex_io::ActorId::opaque(name).expect("an id");
        let path = PathBuf::from("/w/a.snxsch");
        let agent = Subject::agent(id("agent"));
        let person = Subject::person(id("person"));
        for (first, second) in [(&agent, &person), (&person, &agent)] {
            let mut saves = DocumentSaves::default();
            saves.store_write_started(&path);
            for asked in [first, second] {
                saves.queue_behind_store_write((path.clone(), asked.clone()), 7);
                saves.wait_for_bind((path.clone(), asked.clone()), None);
            }
            let after = saves.store_write_ended(&path, None);
            assert!(matches!(after, QueuedAfter::Runs((_, by), 7) if by == person));
            let waiting = saves.take_after_bind();
            assert_eq!(waiting.len(), 1);
            assert_eq!(waiting[0].0.1, person);
        }
    }

    /// The save queued behind a store write that answered keeps its token
    /// and registration until it is handed over: a rename or quit waiting
    /// on the barrier never sees the gap before its own job begins.
    #[test]
    fn a_queued_save_holds_its_token_until_it_is_handed_over() {
        let mut saves = DocumentSaves::default();
        let path = PathBuf::from("/w/a.snxsch");
        let agent = Subject::agent(signex_io::ActorId::opaque("agent").expect("an id"));
        saves.store_write_started(&path);
        saves.queue_behind_store_write((path.clone(), agent), 7);

        let after = saves.store_write_ended(&path, None);
        assert!(matches!(after, QueuedAfter::Runs(_, 7)));
        assert!(saves.is_saving(&path), "still registered");
        let barrier = saves.barrier();
        let waiter = std::thread::spawn({
            let barrier = saves.barrier();
            move || barrier.wait()
        });
        barrier.until_waiting(1);

        saves.queued_handed_over(&path);
        waiter.join().expect("the wait ends once handed over");
        assert!(!saves.is_saving(&path));
    }
}
