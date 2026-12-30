//! `MemoryPersonalStore`: the `PersonalStore` port over a map (#4205). An
//! item is found by its key as given: with no file system, two spellings of
//! one folder are two items.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use signex_io::{
    ContentHash, EffectScope, PersonalItem, PersonalReadOutcome, PersonalRecord, PersonalStore,
    PersonalWrite, Reply, VersionToken, WriteOutcome,
};

/// The records one process keeps for itself, none at first.
#[derive(Debug, Default)]
pub struct MemoryPersonalStore {
    records: Mutex<HashMap<PersonalItem, PersonalRecord>>,
}

impl MemoryPersonalStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn read_now(&self, scope: &EffectScope, at: &PersonalItem) -> PersonalReadOutcome {
        at.readable_in(scope)?;
        Ok(self.records().get(at).cloned())
    }

    /// Compared and replaced under one lock.
    fn write_now(&self, scope: &EffectScope, write: PersonalWrite) -> WriteOutcome {
        if let Err(failure) = write.allowed_in(scope) {
            return WriteOutcome::Failed(failure);
        }
        let mut records = self.records();
        let observed = records.get(&write.at).map(|record| record.version.clone());
        if !write.expect.admits(observed.as_ref()) {
            return WriteOutcome::ExpectationFailed { observed };
        }
        let version = VersionToken::new(ContentHash::of(&write.bytes).to_raw());
        let record = PersonalRecord {
            bytes: write.bytes,
            version: version.clone(),
        };
        records.insert(write.at, record);
        WriteOutcome::Written { version }
    }

    // A poisoned lock only means a panic elsewhere while it was held; the
    // map is whole after every step, so it is used as it is.
    fn records(&self) -> MutexGuard<'_, HashMap<PersonalItem, PersonalRecord>> {
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PersonalStore for MemoryPersonalStore {
    fn read(&self, scope: &EffectScope, at: PersonalItem, reply: Reply<PersonalReadOutcome>) {
        reply.send(self.read_now(scope, &at));
    }

    fn write(&self, scope: &EffectScope, write: PersonalWrite, reply: Reply<WriteOutcome>) {
        reply.send(self.write_now(scope, write));
    }
}

#[cfg(test)]
mod tests {
    use signex_io::personal_store_conformance::{
        personal_store_keeps_its_contract, read, scope_of, write,
    };
    use signex_io::{Expect, StoreKey, WriteOutcome};

    use super::MemoryPersonalStore;

    fn key(path: &str) -> StoreKey {
        StoreKey::root(path).expect("a root key")
    }

    #[test]
    fn the_memory_store_keeps_the_contract() {
        let store = MemoryPersonalStore::new();
        personal_store_keeps_its_contract(&store, &key("/work/a"), &key("/work/b"));
    }

    #[test]
    fn a_new_store_knows_nothing_of_the_one_before() {
        let project = key("/work/a");
        let scope = scope_of(&project);
        let before = MemoryPersonalStore::new();
        let written = write(&before, &scope, &project, b"{}", Expect::Absent);
        assert!(matches!(written, WriteOutcome::Written { .. }));

        let fresh = MemoryPersonalStore::new();

        assert_eq!(read(&fresh, &scope, &project), Ok(None));
    }
}
