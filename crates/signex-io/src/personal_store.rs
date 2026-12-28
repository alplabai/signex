//! The port for a person's own records, kept outside every project
//! (ADR-0006, port table: `PersonalStore`, N11; #4205). A request names a
//! kind and an item, never a path, so the caller reaches no other file of
//! the data folder. The first kind is this computer's record of a project's
//! notebook results; listing and removing land with the kinds that need them.
//! Completion-style, like every driven port.

use crate::{EffectScope, Expect, Failure, Reply, StoreKey, VersionToken, WriteOutcome};

/// The most bytes one notebook result record takes: two hashes.
const NOTEBOOK_RESULTS_MAX_BYTES: u64 = 64 * 1024;

/// What a personal record is: a value an adapter reads the name and the
/// limit of, never a list it matches on (ADR-0006 N11, "Adapters address
/// items by opaque kind name"). Not `Copy`, so a name made at run time fits
/// later without a change for its users.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PersonalKind {
    name: &'static str,
    locality: Locality,
    max_bytes: u64,
}

/// Whom a kind of record belongs to (ADR-0008 D18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locality {
    /// This computer: never synced or mirrored, so a record brought from
    /// another one is never taken for this one's.
    Machine,
    /// The person, on every computer they use.
    Person,
}

impl PersonalKind {
    /// Which results file this computer last wrote for a project, and the
    /// helper files that run used. Its item is the project's root.
    pub const NOTEBOOK_RESULTS: Self = Self {
        name: "cell-results",
        locality: Locality::Machine,
        max_bytes: NOTEBOOK_RESULTS_MAX_BYTES,
    };

    /// The name an adapter keeps records of this kind under: one plain name,
    /// no path.
    pub const fn name(&self) -> &str {
        self.name
    }

    pub const fn locality(&self) -> Locality {
        self.locality
    }

    /// The most bytes a record of this kind takes. A longer one is neither
    /// written nor read.
    pub const fn max_bytes(&self) -> u64 {
        self.max_bytes
    }
}

/// One record: the `item` of a `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PersonalItem {
    pub kind: PersonalKind,
    pub item: StoreKey,
}

impl PersonalItem {
    /// Whether `scope` may read this record: its read confine names the very
    /// project, not a folder above it. The project needs no bound root,
    /// since nothing in it is read. Every adapter asks this first.
    ///
    /// # Errors
    ///
    /// `RefusedReference` for a project the scope does not name.
    pub fn readable_in(&self, scope: &EffectScope) -> Result<(), Failure> {
        named(scope.confine().read().contains(&self.item))
    }
}

/// One conditional write of a whole record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalWrite {
    pub at: PersonalItem,
    pub bytes: Vec<u8>,
    pub expect: Expect,
}

impl PersonalWrite {
    /// Whether `scope` may make this write, and the record fits its kind, as
    /// [`PersonalItem::readable_in`] with the write confine. Every adapter
    /// asks this first.
    ///
    /// # Errors
    ///
    /// `RefusedReference` for a project the scope does not name; `Io` for a
    /// record longer than its kind takes.
    pub fn allowed_in(&self, scope: &EffectScope) -> Result<(), Failure> {
        named(scope.confine().write().contains(&self.at.item))?;
        let max_bytes = self.at.kind.max_bytes();
        if self.bytes.len() as u64 > max_bytes {
            return Err(Failure::Io(format!(
                "the record is larger than {max_bytes} bytes"
            )));
        }
        Ok(())
    }
}

fn named(is_named: bool) -> Result<(), Failure> {
    if is_named {
        Ok(())
    } else {
        Err(Failure::RefusedReference)
    }
}

/// A record as it was read, with the version a write of it expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalRecord {
    pub bytes: Vec<u8>,
    pub version: VersionToken,
}

/// `Ok(None)`: there is no such record. A record that is there and cannot be
/// read is an `Err`, never a missing one.
pub type PersonalReadOutcome = Result<Option<PersonalRecord>, Failure>;

/// Keeping a person's own records.
pub trait PersonalStore: Send + Sync {
    /// Read the record `at`, within `scope`'s read confine. Nothing is made.
    fn read(&self, scope: &EffectScope, at: PersonalItem, reply: Reply<PersonalReadOutcome>);

    /// Write `write.bytes` as the record `write.at` when `write.expect`
    /// holds, within `scope`'s write confine. The record is replaced whole
    /// or left as it was.
    fn write(&self, scope: &EffectScope, write: PersonalWrite, reply: Reply<WriteOutcome>);
}
