//! The bookkeeping of the saves that write through the document store
//! (write-ledger.md, Stage C): which store writes have not answered, the one
//! save queued behind each, the files whose last store write was lost, and
//! the saves that wait for their project's bind. What it holds is plain data
//! on the update thread ([`super::store_saves`]); the queued save's barrier
//! token is counted in the ledger.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_io::OriginClass;
use signex_types::path_key::order_key;

use super::store_saves::{AskedSave, FileWriteTicket, QueuedAfter, SeenVersion};
use super::{DocumentSaves, InFlight, relock};
use crate::persist::ContentHash;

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
        // What an earlier refusal found is settled by this write.
        self.port.seen.remove(path);
        self.port.writing.insert(path.to_path_buf(), false);
    }

    /// Whether a store write of `path`'s file has not answered yet.
    pub fn is_store_writing(&self, path: &Path) -> bool {
        self.port.writing.contains_key(path)
    }

    /// Whether the store write of `path`'s file is past its deadline.
    pub fn is_store_write_overdue(&self, path: &Path) -> bool {
        self.port.writing.get(path) == Some(&true)
    }

    /// The store write of `path` passed its deadline: it keeps everything it
    /// holds, and the save queued behind it is refused (released here).
    pub fn store_write_overdue(&mut self, path: &Path) -> Option<AskedSave> {
        *self.port.writing.get_mut(path)? = true;
        self.release_queued(path)
    }

    /// The store write of `path` answered, its write code ended. `lost` is
    /// the hash of its bytes when its answer was lost. The queued save is
    /// released here either way; the caller runs or refuses it.
    pub fn store_write_ended(&mut self, path: &Path, lost: Option<ContentHash>) -> QueuedAfter {
        let overdue = self.port.writing.remove(path) == Some(true);
        if let Some(hash) = lost {
            self.port.lost.insert(path.to_path_buf(), hash);
        }
        if lost.is_some() || overdue {
            return self
                .release_queued(path)
                .map_or(QueuedAfter::None, QueuedAfter::Refused);
        }
        self.port
            .queued
            .remove(path)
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
    /// in-flight token and its `saving` registration now. A save already
    /// queued there stands for it, since it encodes the sheet when it runs;
    /// it runs for the person once a person asked too.
    /// `mark` comes back with it ([`QueuedAfter::Runs`]).
    pub fn queue_behind_store_write(&mut self, asked: AskedSave, mark: u64) {
        let path = asked.0.clone();
        if let Some(((_, held), _)) = self.port.queued.get_mut(&path) {
            run_for_a_person(held, asked.1);
            return;
        }
        *self.saving.entry(order_key(&path)).or_default() += 1;
        *relock(&self.ledger.in_flight) += 1;
        self.port.queued.insert(path, (asked, mark));
    }

    /// Release the save queued behind `path`'s write: its token and registration.
    fn release_queued(&mut self, path: &Path) -> Option<AskedSave> {
        let (asked, _) = self.port.queued.remove(path)?;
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
        let closed: Vec<PathBuf> = (self.port.queued.iter())
            .filter(|(_, ((path, _), _))| gone(path))
            .map(|(path, _)| path.clone())
            .collect();
        for path in closed {
            self.release_queued(&path);
        }
        self.port
            .after_bind
            .retain(|((path, _), from)| !gone(from.as_ref().unwrap_or(path)));
    }

    /// The hash of the bytes the lost store write of `path` carried, while
    /// no read has verified the file since.
    pub fn lost_store_write(&self, path: &Path) -> Option<ContentHash> {
        self.port.lost.get(path).copied()
    }

    /// A read verified `path`'s file after its lost store write.
    pub fn store_write_verified(&mut self, path: &Path) {
        self.port.lost.remove(path);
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
        self.port.writing.get(path) == Some(&false)
            || self.port.queued.contains_key(path)
            || self.waits_for_bind(path)
    }

    /// A save of `path` was refused: the store found `seen` there.
    pub fn note_seen_version(&mut self, path: &Path, seen: SeenVersion) {
        self.port.seen.insert(path.to_path_buf(), seen);
    }

    /// What the last refused save of `path` found there; `None` when no
    /// store save of it was refused so.
    pub fn seen_version(&self, path: &Path) -> Option<SeenVersion> {
        self.port.seen.get(path).copied()
    }

    /// The task writing `path` stopped without an answer: whether it landed
    /// is not known, and the save queued behind it is refused (released
    /// here).
    pub fn store_write_stopped(&mut self, path: &Path) -> Option<AskedSave> {
        self.port.writing.remove(path);
        self.release_queued(path)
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

    /// Keep one file write until another write or a bind ends.
    pub fn hold_file_write(&mut self) -> FileWriteTicket {
        self.port.last_file_write += 1;
        let ticket = FileWriteTicket(self.port.last_file_write);
        self.port.file_writes.push(ticket);
        ticket
    }

    /// Every file write that waits, in the order they were asked.
    pub fn take_file_writes(&mut self) -> Vec<FileWriteTicket> {
        std::mem::take(&mut self.port.file_writes)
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

    /// Two files whose names differ only in case each keep their own queued
    /// save: one never stands for the other.
    #[test]
    fn case_twins_do_not_share_a_queued_save() {
        let person = Subject::person(signex_io::ActorId::opaque("person").expect("an id"));
        let twins = ["/w/Lib.snxsch", "/w/lib.snxsch"].map(PathBuf::from);
        let mut saves = DocumentSaves::default();
        saves.store_write_started(&twins[0]);
        assert!(!saves.is_store_writing(&twins[1]));
        saves.store_write_started(&twins[1]);
        for twin in &twins {
            saves.queue_behind_store_write((twin.clone(), person.clone()), 7);
        }
        for twin in &twins {
            let after = saves.store_write_ended(twin, None);
            assert!(matches!(after, QueuedAfter::Runs((path, _), 7) if path == *twin));
        }
    }

    /// The save queued behind a store write that answered keeps its token
    /// and registration until it is handed over: a rename waiting for the
    /// file, or quit, never sees the gap before its own job begins.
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
        let barrier = saves.quit_drain();
        let waiter = std::thread::spawn({
            let barrier = saves.quit_drain();
            move || barrier.wait()
        });
        barrier.until_waiting(1);

        saves.queued_handed_over(&path);
        waiter.join().expect("the wait ends once handed over");
        assert!(!saves.is_saving(&path));
    }
}
