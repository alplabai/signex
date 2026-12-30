//! The records of owed moves (#1510): one small file beside the copies for
//! each name a copy leaves, so a later move of the same copy replaces the
//! record instead of adding one. It outlives a move that keeps failing until
//! the app quits. Every change of a record is made under one lock, so one
//! that only goes while it names a target never takes a newer one.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use signex_io::{OwedMove, RecoveryNames, RecoveryNote, RecoveryRefusal, StoreKey};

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
        let entry = Entry::of(from.document(), to);
        let _changing = self.changing_records();
        serde_json::to_vec(&entry)
            .map_err(|error| Why::other(error.to_string()))
            .and_then(|bytes| self.folder.write(&record, &bytes))
            .map_err(|why| RecoveryRefusal::RecordNotWritten {
                record,
                why: why.text,
            })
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
    pub(super) fn leads_to(&self, entry: &Entry, targets: &[StoreKey]) -> bool {
        targets
            .iter()
            .any(|target| (self.case).is_same_document(&document_path(target), &entry.new))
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

    /// Every recorded move, in the order of their names.
    pub(super) fn owed_moves(&mut self) -> Result<Vec<OwedMove>, RecoveryRefusal> {
        let mut records = match self.folder.names_with(RECORD_EXTENSION) {
            Ok(records) => records,
            Err(why) if why.is_missing() => Vec::new(),
            Err(why) => return Err(RecoveryRefusal::FolderUnusable { why: why.text }),
        };
        records.sort();
        let mut owed = Vec::with_capacity(records.len());
        for record in records {
            match self.entry(&record) {
                Ok(Some(entry)) => match (key_of(&entry.old), key_of(&entry.new)) {
                    (Some(from), Some(to)) => owed.push(OwedMove { record, from, to }),
                    _ => self.note_unreadable(record, "it names no document".to_string()),
                },
                Ok(None) => {}
                Err(why) => self.note_unreadable(record, why),
            }
        }
        Ok(owed)
    }
}

/// The whole path of a document as one root key; `None` for an empty one.
fn key_of(document: &Path) -> Option<StoreKey> {
    StoreKey::root(document.as_os_str().as_encoded_bytes()).ok()
}
