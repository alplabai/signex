//! `MemoryRecoveryStore`: the `RecoveryStore` port over maps. With no file
//! system two spellings are two documents, so the names for a volume that
//! keeps case are the current ones, and no copy is taken from a name that
//! merges spellings. No write fails half way, so there is nothing to sweep.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use signex_io::{
    ClosedCopy, CompareWith, CopyMove, CopyState, DifferingCopy, EffectScope, FinishedMoves,
    FolderMoves, MAX_OWED_MOVES_PER_PASS, OwedMove, OwedMoveNames, RecordedMove, RecoveryNames,
    RecoveryNote, RecoveryNoted, RecoveryRefusal, RecoveryStore, Reply, StoreKey, SweptTempFiles,
};

/// Why a copy cannot be read: there is none.
const NO_COPY: &str = "there is no such copy";

/// A document's bytes and when it was saved; `None` when there is none.
type Documents = dyn Fn(&StoreKey) -> Option<(Vec<u8>, SystemTime)> + Send + Sync;

/// The copies one process keeps for itself, none at first.
pub struct MemoryRecoveryStore {
    documents: Box<Documents>,
    kept: Mutex<Kept>,
}

#[derive(Debug, Clone)]
struct KeptCopy {
    bytes: Vec<u8>,
    written: SystemTime,
}

#[derive(Debug, Default)]
struct Kept {
    copies: HashMap<String, KeptCopy>,
    /// The documents of each owed move, under the name of the copy to move.
    owed: BTreeMap<String, (StoreKey, StoreKey)>,
    last_write: Option<SystemTime>,
}

impl fmt::Debug for MemoryRecoveryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryRecoveryStore")
            .field("kept", &self.kept)
            .finish_non_exhaustive()
    }
}

impl MemoryRecoveryStore {
    /// An empty store that looks a document up in `documents`: what the run
    /// holds under its key now.
    pub fn new(
        documents: impl Fn(&StoreKey) -> Option<(Vec<u8>, SystemTime)> + Send + Sync + 'static,
    ) -> Self {
        Self {
            documents: Box::new(documents),
            kept: Mutex::default(),
        }
    }

    /// Do `work` under one lock and answer it with its notes.
    fn answer<T>(
        &self,
        reply: Reply<RecoveryNoted<T>>,
        work: impl FnOnce(&mut Kept, &mut Vec<RecoveryNote>) -> Result<T, RecoveryRefusal>,
    ) {
        let mut notes = Vec::new();
        let outcome = work(&mut self.kept(), &mut notes);
        reply.send(RecoveryNoted { outcome, notes });
    }

    // A poisoned lock only means a panic elsewhere while it was held; the
    // maps are whole after every step, so they are used as they are.
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_there(&self, document: &StoreKey) -> bool {
        (self.documents)(document).is_some()
    }

    fn check_now(
        &self,
        kept: &mut Kept,
        names: &RecoveryNames,
        with: CompareWith,
        notes: &mut Vec<RecoveryNote>,
    ) -> Result<CopyState, RecoveryRefusal> {
        let hands_out_copy = matches!(with, CompareWith::Bytes(_));
        if !hands_out_copy {
            kept.adopt(names, notes);
        }
        let Some(copy) = kept.copies.get(current(names)).cloned() else {
            return Ok(CopyState::NoCopy);
        };
        let (bytes, document_written) = match with {
            CompareWith::Bytes(bytes) => (bytes, None),
            CompareWith::Document => (self.documents)(names.document())
                .map(|(bytes, saved)| (bytes, Some(saved)))
                .ok_or_else(|| RecoveryRefusal::DocumentUnreadable {
                    document: names.document().clone(),
                    why: "there is no such document".to_string(),
                })?,
        };
        if copy.bytes == bytes {
            kept.remove(names);
            return Ok(CopyState::RemovedIdentical);
        }
        Ok(CopyState::Differs(DifferingCopy {
            written: copy.written,
            document_written,
            bytes: hands_out_copy.then_some(copy.bytes),
        }))
    }

    /// Finish one owed move; how many copies went.
    fn finish_one(
        &self,
        kept: &mut Kept,
        owed: &OwedMoveNames,
        notes: &mut Vec<RecoveryNote>,
    ) -> usize {
        let (from, to) = (owed.from.document(), owed.to.document());
        let mut found: Vec<(&str, &str)> = Vec::new();
        for (old, new) in owed.from.forms().iter().zip(owed.to.forms()) {
            let (old, new) = (old.name.as_str(), new.name.as_str());
            let is_new = found.iter().all(|(known, _)| *known != old);
            if is_new && old != new && kept.copies.contains_key(old) {
                found.push((old, new));
            }
        }
        kept.owed.remove(&owed.record);
        if !found.is_empty() && (!self.is_there(to) || self.is_there(from)) {
            notes.push(RecoveryNote::MoveDropped {
                from: from.clone(),
                to: to.clone(),
            });
            return 0;
        }
        for (old, new) in &found {
            kept.bring(old, new, to, true, notes);
        }
        found.len()
    }
}

fn current(names: &RecoveryNames) -> &str {
    &names.current(false).name
}

impl Kept {
    /// Now, and later than any copy before, so the newest is always told.
    fn write_time(&mut self) -> SystemTime {
        let now = SystemTime::now();
        let after_last = self.last_write.map(|last| last + Duration::from_micros(1));
        let time = after_last.map_or(now, |after| now.max(after));
        self.last_write = Some(time);
        time
    }

    /// Remove the document's copy, then the record of its move.
    fn remove(&mut self, names: &RecoveryNames) {
        self.copies.remove(current(names));
        self.owed.remove(current(names));
    }

    /// Bring a copy filed under an older build's name to the current one.
    fn adopt(&mut self, names: &RecoveryNames, notes: &mut Vec<RecoveryNote>) {
        for old in names.candidates(false) {
            let is_own = !old.merges_spellings && old.name != current(names);
            if is_own && self.copies.contains_key(&old.name) {
                self.bring(&old.name, current(names), names.document(), false, notes);
            }
        }
    }

    /// Move the copy at `old` to `new`, where the newest of two wins. The
    /// older one is set aside, or with `sets_aside` false left at `old`.
    fn bring(
        &mut self,
        old: &str,
        new: &str,
        document: &StoreKey,
        sets_aside: bool,
        notes: &mut Vec<RecoveryNote>,
    ) {
        let written = |name: &str| self.copies.get(name).map(|copy| copy.written);
        let is_taken = written(new).is_some();
        let old_wins = !is_taken || written(old) > written(new);
        if !old_wins && !sets_aside {
            notes.push(RecoveryNote::LeftUnderOldName {
                document: document.clone(),
                copy: old.to_string(),
            });
            return;
        }
        if is_taken {
            let (older, newer) = if old_wins { (new, old) } else { (old, new) };
            let aside = self.free_aside_name(new);
            self.rename(older, &aside);
            notes.push(RecoveryNote::SetAside {
                document: document.clone(),
                older: older.to_string(),
                newer: newer.to_string(),
                aside,
            });
        }
        if old_wins {
            self.rename(old, new);
        }
    }

    fn free_aside_name(&self, beside: &str) -> String {
        let first = format!("{beside}.older");
        let mut name = first.clone();
        let mut n = 0;
        while self.copies.contains_key(&name) {
            n += 1;
            name = format!("{first}.{n}");
        }
        name
    }

    fn rename(&mut self, from: &str, to: &str) {
        if let Some(copy) = self.copies.remove(from) {
            self.copies.insert(to.to_string(), copy);
        }
    }

    fn move_copy(
        &mut self,
        from: &RecoveryNames,
        to: &RecoveryNames,
        notes: &mut Vec<RecoveryNote>,
    ) -> CopyMove {
        self.adopt(from, notes);
        let (old, new) = (current(from), current(to));
        self.owed.remove(old);
        if old == new || !self.copies.contains_key(old) {
            return CopyMove::NothingToMove;
        }
        let is_taken = self.copies.contains_key(new);
        self.bring(old, new, to.document(), true, notes);
        match is_taken {
            true => CopyMove::TakenResolved,
            false => CopyMove::Landed,
        }
    }

    fn record(&mut self, from: &RecoveryNames, to: &StoreKey) {
        let owed = (from.document().clone(), to.clone());
        self.owed.insert(current(from).to_string(), owed);
    }

    /// The names the document's copy is filed under now, or those of the
    /// document an earlier move still owes it from.
    fn find_copy<'n>(
        &mut self,
        closed: &'n ClosedCopy,
        owed: &'n [OwedMoveNames],
        notes: &mut Vec<RecoveryNote>,
    ) -> Option<&'n RecoveryNames> {
        for spelled in &closed.from {
            self.adopt(spelled, notes);
            if self.copies.contains_key(current(spelled)) {
                return Some(spelled);
            }
        }
        let own = current(closed.from.first()?);
        owed.iter()
            .find(|owed| current(&owed.to) == own && self.copies.contains_key(current(&owed.from)))
            .map(|owed| &owed.from)
    }
}

impl RecoveryStore for MemoryRecoveryStore {
    fn write(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        bytes: Vec<u8>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(reply, |kept, _| {
            names.writable_in(scope)?;
            let written = kept.write_time();
            let copy = KeptCopy { bytes, written };
            kept.copies.insert(current(&names).to_string(), copy);
            Ok(())
        });
    }

    fn remove(&self, scope: &EffectScope, names: RecoveryNames, reply: Reply<RecoveryNoted<()>>) {
        self.answer(reply, |kept, _| {
            names.writable_in(scope)?;
            kept.remove(&names);
            Ok(())
        });
    }

    fn move_copy(
        &self,
        _scope: &EffectScope,
        from: RecoveryNames,
        to: RecoveryNames,
        reply: Reply<RecoveryNoted<CopyMove>>,
    ) {
        self.answer(reply, |kept, notes| Ok(kept.move_copy(&from, &to, notes)));
    }

    fn forget_move(
        &self,
        _scope: &EffectScope,
        from: RecoveryNames,
        targets: Vec<StoreKey>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(reply, |kept, _| {
            let owed = kept.owed.get(current(&from));
            if owed.is_some_and(|(_, to)| targets.contains(to)) {
                kept.owed.remove(current(&from));
            }
            Ok(())
        });
    }

    fn owed_moves(&self, _scope: &EffectScope, reply: Reply<RecoveryNoted<Vec<OwedMove>>>) {
        self.answer(reply, |kept, _| {
            let owed = kept.owed.iter().map(|(record, (from, to))| OwedMove {
                record: record.clone(),
                from: from.clone(),
                to: to.clone(),
            });
            Ok(owed.collect())
        });
    }

    fn finish_moves(
        &self,
        _scope: &EffectScope,
        moves: Vec<OwedMoveNames>,
        into: Option<StoreKey>,
        reply: Reply<RecoveryNoted<FinishedMoves>>,
    ) {
        self.answer(reply, |kept, notes| {
            // Every move given is made or dropped, so no later one starves.
            let mut moves = moves;
            moves.retain(|owed| into.as_ref().is_none_or(|into| owed.to.document() == into));
            if moves.len() > MAX_OWED_MOVES_PER_PASS {
                notes.push(RecoveryNote::LeftForNextPass {
                    owed: moves.len(),
                    left: moves.len() - MAX_OWED_MOVES_PER_PASS,
                });
            }
            let mut report = FinishedMoves::default();
            for owed in moves.iter().take(MAX_OWED_MOVES_PER_PASS) {
                let is_asked = |(from, to): &(StoreKey, StoreKey)| {
                    from == owed.from.document() && to == owed.to.document()
                };
                if kept.owed.get(&owed.record).is_some_and(is_asked) {
                    report.moved += self.finish_one(kept, owed, notes);
                }
            }
            Ok(report)
        });
    }

    fn check(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        with: CompareWith,
        reply: Reply<RecoveryNoted<CopyState>>,
    ) {
        self.answer(reply, |kept, notes| {
            names.readable_in(scope)?;
            self.check_now(kept, &names, with, notes)
        });
    }

    fn read(
        &self,
        scope: &EffectScope,
        names: RecoveryNames,
        reply: Reply<RecoveryNoted<Vec<u8>>>,
    ) {
        self.answer(reply, |kept, _| {
            names.readable_in(scope)?;
            let copy = kept.copies.get(current(&names));
            copy.map(|copy| copy.bytes.clone())
                .ok_or_else(|| RecoveryRefusal::CopyMissing {
                    copy: current(&names).to_string(),
                    why: NO_COPY.to_string(),
                })
        });
    }

    fn sweep_temp_files(
        &self,
        _scope: &EffectScope,
        _min_age: Duration,
        reply: Reply<RecoveryNoted<SweptTempFiles>>,
    ) {
        self.answer(reply, |_, _| Ok(SweptTempFiles::default()));
    }

    fn record_folder_moves(
        &self,
        _scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<Vec<RecordedMove>>>,
    ) {
        self.answer(reply, |kept, notes| {
            let mut recorded = Vec::new();
            for closed in &moves.copies {
                let Some(from) = kept.find_copy(closed, &moves.owed, notes) else {
                    continue;
                };
                let earlier = (moves.owed.iter()).find(|owed| current(&owed.from) == current(from));
                let to = closed.to.document();
                kept.record(from, to);
                recorded.push(RecordedMove {
                    from: from.clone(),
                    to: to.clone(),
                    previous: earlier.map(|owed| owed.to.document().clone()),
                });
            }
            Ok(recorded)
        });
    }

    fn take_back_folder_moves(
        &self,
        _scope: &EffectScope,
        recorded: Vec<RecordedMove>,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(reply, |kept, _| {
            for owed in &recorded {
                let name = current(&owed.from);
                let is_ours = kept.owed.get(name).is_some_and(|(_, to)| *to == owed.to);
                match &owed.previous {
                    Some(previous) => kept.record(&owed.from, previous),
                    None if is_ours => drop(kept.owed.remove(name)),
                    None => {}
                }
            }
            Ok(())
        });
    }

    fn carry_folder_moves(
        &self,
        _scope: &EffectScope,
        moves: FolderMoves,
        reply: Reply<RecoveryNoted<()>>,
    ) {
        self.answer(reply, |kept, notes| {
            for closed in &moves.copies {
                if let Some(from) = kept.find_copy(closed, &moves.owed, notes) {
                    kept.move_copy(from, &closed.to, notes);
                }
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    use signex_io::recovery_store_conformance::{
        RecoveryGround, recovery_store_keeps_its_contract,
    };
    use signex_io::{RecoveryStore, StoreKey};

    use super::MemoryRecoveryStore;

    type Saved = Arc<Mutex<HashMap<StoreKey, (Vec<u8>, SystemTime)>>>;

    struct Ground {
        saved: Saved,
        store: MemoryRecoveryStore,
    }

    impl Ground {
        fn new() -> Self {
            let saved = Saved::default();
            let seen = Arc::clone(&saved);
            let look_up = move |key: &StoreKey| seen.lock().expect("documents").get(key).cloned();
            Self {
                saved,
                store: MemoryRecoveryStore::new(look_up),
            }
        }
    }

    impl RecoveryGround for Ground {
        fn store(&self) -> &dyn RecoveryStore {
            &self.store
        }

        fn document(&self, name: &str) -> StoreKey {
            StoreKey::root(format!("/work/{name}")).expect("a root key")
        }

        fn save(&self, key: &StoreKey, bytes: &[u8]) {
            let document = (bytes.to_vec(), SystemTime::now());
            let mut saved = self.saved.lock().expect("documents");
            saved.insert(key.clone(), document);
        }

        fn drop_document(&self, key: &StoreKey) {
            self.saved.lock().expect("documents").remove(key);
        }

        // The store tells the newest of two writes by itself.
        fn pause(&self) {}
    }

    #[test]
    fn the_memory_store_keeps_the_contract() {
        recovery_store_keeps_its_contract(Ground::new);
    }
}
