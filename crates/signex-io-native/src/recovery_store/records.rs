//! The records of owed moves (#1510): one small file beside the copies for
//! each name a copy leaves, so a later move of the same copy replaces the
//! record instead of adding one. It outlives a move that keeps failing until
//! the app quits. Every change of a record is made under one lock, so one
//! that only goes while it names a target never takes a newer one.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use signex_io::{EffectScope, OwedMove, RecoveryNames, RecoveryNote, RecoveryRefusal, StoreKey};

use super::Work;
use super::case_rule::document_path;
use super::folder::Why;

const RECORD_EXTENSION: &str = "move";

/// Held while a record is written or removed. It guards files alone.
static CHANGING: Mutex<()> = Mutex::new(());

/// The two documents of an owed move, as every build so far wrote them.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Entry {
    pub(super) old: PathBuf,
    pub(super) new: PathBuf,
}

impl Entry {
    pub(super) fn of(from: &StoreKey, to: &StoreKey) -> Self {
        Self {
            old: document_path(from),
            new: document_path(to),
        }
    }
}

/// The record of the move of the copy filed as `copy`.
pub(super) fn record_name(copy: &str) -> String {
    format!("{copy}.{RECORD_EXTENSION}")
}

impl Work<'_> {
    fn changing_records(&self) -> MutexGuard<'static, ()> {
        CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Record that the copy of `from`'s document is owed to `to`, in place of
    /// any earlier record for it.
    pub(super) fn record(
        &self,
        from: &RecoveryNames,
        to: &StoreKey,
    ) -> Result<(), RecoveryRefusal> {
        let record = record_name(&self.case.current(from));
        let changing = self.changing_records();
        self.write_record(&changing, record, &Entry::of(from.document(), to))
    }

    fn write_record(
        &self,
        _changing: &MutexGuard<'static, ()>,
        record: String,
        entry: &Entry,
    ) -> Result<(), RecoveryRefusal> {
        let bytes =
            serde_json::to_vec(entry).map_err(|error| RecoveryRefusal::RecordNotEncoded {
                why: error.to_string(),
            })?;
        (self.folder.write(&record, &bytes)).map_err(|why| RecoveryRefusal::RecordNotWritten {
            record,
            why: why.text,
        })
    }

    /// Take the record of `from`'s copy back while it still leads to `to`:
    /// it leads to `previous` again, or goes without one.
    pub(super) fn take_back(
        &mut self,
        from: &RecoveryNames,
        to: &StoreKey,
        previous: Option<&StoreKey>,
    ) {
        let record = record_name(&self.case.current(from));
        let ours = Entry::of(from.document(), to);
        let Some(previous) = previous else {
            return self.forget_if(record, |now| *now == ours);
        };
        let changing = self.changing_records();
        match self.entry(&record) {
            Ok(Some(now)) if now == ours => {
                let earlier = Entry::of(from.document(), previous);
                if let Err(refusal) = self.write_record(&changing, record, &earlier) {
                    self.notes.push(RecoveryNote::WentOnWithout(refusal));
                }
            }
            Ok(_) => {}
            Err(why) => self.note_unreadable(record, why),
        }
    }

    /// [`Work::record`], where a record that cannot be written stops nothing.
    pub(super) fn record_or_note(&mut self, from: &RecoveryNames, to: &StoreKey) {
        if let Err(refusal) = self.record(from, to) {
            self.notes.push(RecoveryNote::WentOnWithout(refusal));
        }
    }

    /// Forget the move of the copy filed as `copy`, whatever it names.
    pub(super) fn forget(&mut self, copy: &str) {
        let changing = self.changing_records();
        self.remove_record(&changing, record_name(copy));
    }

    /// Forget the move `record` holds while `is_done` says so of it.
    pub(super) fn forget_if(&mut self, record: String, is_done: impl FnOnce(&Entry) -> bool) {
        let changing = self.changing_records();
        match self.entry(&record) {
            Ok(Some(entry)) if is_done(&entry) => self.remove_record(&changing, record),
            Ok(_) => {}
            Err(why) => self.note_unreadable(record, why),
        }
    }

    fn remove_record(&mut self, _changing: &MutexGuard<'static, ()>, record: String) {
        if let Err(why) = self.folder.remove(&record) {
            self.notes.push(RecoveryNote::RecordNotCleared {
                record,
                why: why.text,
            });
        }
    }

    /// Whether `entry` moves a copy to one of `targets`.
    pub(super) fn leads_to<'k>(
        &self,
        entry: &Entry,
        mut targets: impl Iterator<Item = &'k StoreKey>,
    ) -> bool {
        targets.any(|target| (self.case).is_same_document(&document_path(target), &entry.new))
    }

    /// The move `record` holds; `None` when there is no such record.
    pub(super) fn entry(&self, record: &str) -> Result<Option<Entry>, String> {
        match self.folder.read(record) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| error.to_string()),
            Err(why) if why.is_missing() => Ok(None),
            Err(why) => Err(why.text),
        }
    }

    /// [`Work::entry`], read while no record changes.
    pub(super) fn settled_entry(&self, record: &str) -> Result<Option<Entry>, String> {
        let _changing = self.changing_records();
        self.entry(record)
    }

    pub(super) fn note_unreadable(&mut self, record: String, why: String) {
        self.notes
            .push(RecoveryNote::RecordUnreadable { record, why });
    }

    /// The names of the records, in order.
    pub(super) fn records(&self) -> Result<Vec<String>, Why> {
        let mut records = match self.folder.listed() {
            Ok(listed) => listed.with(RECORD_EXTENSION).names,
            Err(why) if why.is_missing() => Vec::new(),
            Err(why) => return Err(why),
        };
        records.sort();
        Ok(records)
    }

    /// The recorded moves into a document `scope` reads, or every one for a
    /// scope over the whole store, in the order of their names.
    pub(super) fn owed_moves(
        &mut self,
        scope: &EffectScope,
    ) -> Result<Vec<OwedMove>, RecoveryRefusal> {
        let lists_all = scope.reaches_whole_store().is_ok();
        let records =
            (self.records()).map_err(|why| RecoveryRefusal::FolderUnusable { why: why.text })?;
        let mut owed = Vec::with_capacity(records.len());
        for record in records {
            match self.recorded_ends(&record) {
                Ok(Some((from, to))) => {
                    if lists_all || self.case.is_named(scope.confine().read(), &to) {
                        owed.push(OwedMove { record, from, to });
                    }
                }
                Err(why) if scope.hears_of_unreadable_records() => {
                    self.note_unreadable(record, why);
                }
                Ok(None) | Err(_) => {}
            }
        }
        Ok(owed)
    }

    /// The documents of the move `record` holds; `None` when there is no such
    /// record.
    fn recorded_ends(&self, record: &str) -> Result<Option<(StoreKey, StoreKey)>, String> {
        let Some(entry) = self.entry(record)? else {
            return Ok(None);
        };
        (key_of(&entry.old).zip(key_of(&entry.new)))
            .map(Some)
            .ok_or_else(|| "it names no document".to_string())
    }
}

/// The whole path of a document as one root key; `None` for an empty one.
pub(super) fn key_of(document: &Path) -> Option<StoreKey> {
    StoreKey::root(document.as_os_str().as_encoded_bytes()).ok()
}
