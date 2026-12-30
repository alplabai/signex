//! The row edit locks one open server library holds. Their ids stay here:
//! never in an answer, an error or a log line.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use signex_io::{ActorId, EffectScope, OriginClass};
use signex_library::adapters::database::{
    DatabaseAdapter, LockTarget, RowLock, RowLockSession, with_row_lock,
};
use signex_library::ports::{HeldRow, LockAnswer, LockAsk, RowAt};
use signex_library::{LibraryAdapter, LibraryError, RowId};

#[derive(Default)]
pub(super) struct RowLocks {
    held: Mutex<HashMap<RowAt, HeldLock>>,
    /// The rows held for one job's write alone, apart from the editors'.
    for_writes: Mutex<HashMap<RowAt, (LockOwner, ForWrite)>>,
}

/// What one job holds a row by.
#[derive(Clone)]
enum ForWrite {
    Taken(RowLock),
    /// The server does not have the row yet, so there is nothing to lock.
    NewRow,
}

/// The subject a lock belongs to: who asked, for which user.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct LockOwner(OriginClass, ActorId);

impl LockOwner {
    pub(super) fn of(scope: &EffectScope) -> Self {
        Self(scope.origin().clone(), scope.actor().clone())
    }
}

#[derive(Clone)]
struct HeldLock {
    owner: LockOwner,
    /// The lock as taken. Only its target is read, so a save marks it for
    /// release without waiting for a renew that holds the session.
    taken: RowLock,
    session: Arc<Mutex<RowLockSession>>,
}

impl RowLocks {
    fn held(&self) -> MutexGuard<'_, HashMap<RowAt, HeldLock>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock `asked_by` holds on `at`, if any is held. Refused when it is
    /// another subject's.
    fn lock_of(&self, asked_by: &LockOwner, at: &RowAt) -> Result<Option<HeldLock>, LibraryError> {
        let held = self.held().get(at).cloned();
        if held.as_ref().is_some_and(|held| held.owner != *asked_by) {
            return Err(taken_by_another(at));
        }
        Ok(held)
    }

    /// [`Self::lock_of`], where one has to be held.
    fn own_lock(&self, asked_by: &LockOwner, at: &RowAt) -> Result<HeldLock, LibraryError> {
        self.lock_of(asked_by, at)?.ok_or_else(|| {
            LibraryError::NotFound(format!("no edit lock is held on {}", target_of(at)))
        })
    }

    pub(super) fn answer(
        &self,
        server: &Arc<DatabaseAdapter>,
        asked_by: &LockOwner,
        ask: LockAsk,
    ) -> Result<LockAnswer, LibraryError> {
        match ask {
            LockAsk::Take(at) => self.take(server, asked_by, at),
            LockAsk::Renew(at) => self.renew(asked_by, &at),
            LockAsk::ReleaseWithNextWrite(at) => {
                server.release_lock_with_next_save(&self.own_lock(asked_by, &at)?.taken);
                Ok(LockAnswer::Released)
            }
            LockAsk::Release(at) => self.release(server, asked_by, &at),
            LockAsk::TakeForWrite(at) => self.take_for_write(server, asked_by, at),
            LockAsk::ReleaseAfterWrite(at) => self.release_after_write(server, asked_by, &at),
            LockAsk::List => {
                let listed = server.list_row_locks()?;
                let rows = listed.into_iter().map(|lock| HeldRow {
                    at: RowAt {
                        table: lock.table,
                        row: RowId::from_uuid(lock.row_id),
                    },
                    holder: lock.holder,
                    mine: lock.mine,
                });
                Ok(LockAnswer::Listed(rows.collect()))
            }
        }
    }

    fn take(
        &self,
        server: &Arc<DatabaseAdapter>,
        asked_by: &LockOwner,
        at: RowAt,
    ) -> Result<LockAnswer, LibraryError> {
        self.lock_of(asked_by, &at)?;
        let started =
            RowLockSession::start(Arc::clone(server), target_of(&at), None, Instant::now());
        let session = match started {
            Ok(session) => session,
            Err(LibraryError::Locked { holder, .. }) => return Ok(LockAnswer::HeldBy { holder }),
            Err(error) => return Err(error),
        };
        let lock = HeldLock {
            owner: asked_by.clone(),
            taken: session.lock().clone(),
            session: Arc::new(Mutex::new(session)),
        };
        self.held().insert(at, lock);
        Ok(LockAnswer::Held)
    }

    fn renew(&self, asked_by: &LockOwner, at: &RowAt) -> Result<LockAnswer, LibraryError> {
        let held = self.own_lock(asked_by, at)?;
        let renewed = session(&held).tick(Instant::now());
        match renewed {
            Ok(()) => Ok(LockAnswer::Held),
            Err(LibraryError::Locked { holder, .. }) => {
                self.held().remove(at);
                Ok(LockAnswer::HeldBy { holder })
            }
            Err(error) => Err(error),
        }
    }

    /// Waits for a renew still running. A lost lock has nothing to release.
    fn release(
        &self,
        server: &DatabaseAdapter,
        asked_by: &LockOwner,
        at: &RowAt,
    ) -> Result<LockAnswer, LibraryError> {
        let Some(held) = self.lock_of(asked_by, at)? else {
            return Ok(LockAnswer::Released);
        };
        self.held().remove(at);
        let lock = {
            let session = session(&held);
            (!session.is_lost()).then(|| session.lock().clone())
        };
        if let Some(lock) = lock {
            server.release_lock(&lock)?;
        }
        Ok(LockAnswer::Released)
    }

    fn for_writes(&self) -> MutexGuard<'_, HashMap<RowAt, (LockOwner, ForWrite)>> {
        self.for_writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold `at` for one job. Any lock this host holds on it serves, whoever
    /// took it: taking it again would end that one with the job's.
    fn take_for_write(
        &self,
        server: &DatabaseAdapter,
        asked_by: &LockOwner,
        at: RowAt,
    ) -> Result<LockAnswer, LibraryError> {
        let target = target_of(&at);
        if server.holds_lock(&target) {
            return Ok(LockAnswer::AlreadyHeld);
        }
        let (held, answer) = match server.acquire_lock(target, None) {
            Ok(lock) => (ForWrite::Taken(lock), LockAnswer::Held),
            Err(LibraryError::Locked { holder, .. }) => return Ok(LockAnswer::HeldBy { holder }),
            Err(LibraryError::NotFound(_)) => {
                must_be_new(server, &at)?;
                (ForWrite::NewRow, LockAnswer::NotThereYet)
            }
            Err(error) => return Err(error),
        };
        self.for_writes().insert(at, (asked_by.clone(), held));
        Ok(answer)
    }

    fn release_after_write(
        &self,
        server: &DatabaseAdapter,
        asked_by: &LockOwner,
        at: &RowAt,
    ) -> Result<LockAnswer, LibraryError> {
        let held = {
            let mut for_writes = self.for_writes();
            let is_anothers = for_writes
                .get(at)
                .is_some_and(|(owner, _)| owner != asked_by);
            if is_anothers {
                return Err(taken_by_another(at));
            }
            for_writes.remove(at)
        };
        if let Some((_, ForWrite::Taken(lock))) = held {
            server.release_lock(&lock)?;
        }
        Ok(LockAnswer::Released)
    }

    fn is_new_row(&self, at: &RowAt) -> bool {
        matches!(self.for_writes().get(at), Some((_, ForWrite::NewRow)))
    }

    /// Run `write`, a write of the row `at`, under the row's lock: the one
    /// held already, or one taken for this write. A row the server does not
    /// have yet has none to take and is written as it is.
    pub(super) fn write_under<T>(
        &self,
        server: &DatabaseAdapter,
        at: &RowAt,
        write: impl FnOnce() -> Result<T, LibraryError>,
    ) -> Result<T, LibraryError> {
        let target = target_of(at);
        if server.holds_lock(&target) {
            let written = write()?;
            // The write gave the lock up when it was asked to.
            if !server.holds_lock(&target) {
                self.held().remove(at);
            }
            return Ok(written);
        }
        if self.is_new_row(at) {
            return write();
        }
        let mut write = Some(write);
        let locked = with_row_lock(server, target, |_| {
            write.take().map_or_else(
                || Err(LibraryError::Backend("the write ran twice".into())),
                |run| run(),
            )
        });
        match (locked, write) {
            // The lock was refused before the write ran.
            (Err(LibraryError::NotFound(_)), Some(run)) => {
                must_be_new(server, at)?;
                run()
            }
            (result, _) => result,
        }
    }
}

/// `Ok` only when the server really has no row `at`.
fn must_be_new(server: &DatabaseAdapter, at: &RowAt) -> Result<(), LibraryError> {
    let why = match server.read_row(&at.table, at.row) {
        Err(LibraryError::NotFound(_)) => return Ok(()),
        Ok(_) => "the server has the row but would not lock it".to_owned(),
        Err(error) => format!("the row could not be read ({error})"),
    };
    Err(LibraryError::Backend(format!(
        "could not take the row lock: {why}"
    )))
}

fn taken_by_another(at: &RowAt) -> LibraryError {
    LibraryError::Unauthorized(format!(
        "the edit lock on {} was taken by another subject",
        target_of(at)
    ))
}

fn target_of(at: &RowAt) -> LockTarget {
    LockTarget::row(&at.table, at.row.as_uuid())
}

/// A renew that panicked leaves the session usable.
fn session(held: &HeldLock) -> MutexGuard<'_, RowLockSession> {
    held.session.lock().unwrap_or_else(PoisonError::into_inner)
}
