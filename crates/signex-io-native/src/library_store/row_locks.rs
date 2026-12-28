//! The row edit locks one open server library holds. Their ids stay here:
//! never in an answer, an error or a log line.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use signex_library::adapters::database::{
    DatabaseAdapter, LockTarget, RowLock, RowLockSession, with_row_lock,
};
use signex_library::ports::{HeldRow, LockAnswer, LockAsk, RowAt};
use signex_library::{LibraryAdapter, LibraryError, RowId};

#[derive(Default)]
pub(super) struct RowLocks {
    held: Mutex<HashMap<RowAt, HeldLock>>,
}

#[derive(Clone)]
struct HeldLock {
    /// The lock as taken. Only its target is read, so a save marks it for
    /// release without waiting for a renew that holds the session.
    taken: RowLock,
    session: Arc<Mutex<RowLockSession>>,
}

impl RowLocks {
    fn held(&self) -> MutexGuard<'_, HashMap<RowAt, HeldLock>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock held on `at`.
    fn lock_on(&self, at: &RowAt) -> Result<HeldLock, LibraryError> {
        let held = self.held().get(at).cloned();
        held.ok_or_else(|| {
            LibraryError::NotFound(format!("no edit lock is held on {}", target_of(at)))
        })
    }

    pub(super) fn answer(
        &self,
        server: &Arc<DatabaseAdapter>,
        ask: LockAsk,
    ) -> Result<LockAnswer, LibraryError> {
        match ask {
            LockAsk::Take(at) => self.take(server, at),
            LockAsk::Renew(at) => self.renew(&at),
            LockAsk::ReleaseWithNextWrite(at) => {
                server.release_lock_with_next_save(&self.lock_on(&at)?.taken);
                Ok(LockAnswer::Released)
            }
            LockAsk::Release(at) => self.release(server, &at),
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

    fn take(&self, server: &Arc<DatabaseAdapter>, at: RowAt) -> Result<LockAnswer, LibraryError> {
        let started =
            RowLockSession::start(Arc::clone(server), target_of(&at), None, Instant::now());
        let session = match started {
            Ok(session) => session,
            Err(LibraryError::Locked { holder, .. }) => return Ok(LockAnswer::HeldBy { holder }),
            Err(error) => return Err(error),
        };
        let lock = HeldLock {
            taken: session.lock().clone(),
            session: Arc::new(Mutex::new(session)),
        };
        self.held().insert(at, lock);
        Ok(LockAnswer::Held)
    }

    fn renew(&self, at: &RowAt) -> Result<LockAnswer, LibraryError> {
        let held = self.lock_on(at)?;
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
    fn release(&self, server: &DatabaseAdapter, at: &RowAt) -> Result<LockAnswer, LibraryError> {
        let held = self.held().remove(at);
        let Some(held) = held else {
            return Ok(LockAnswer::Released);
        };
        let lock = {
            let session = session(&held);
            (!session.is_lost()).then(|| session.lock().clone())
        };
        if let Some(lock) = lock {
            server.release_lock(&lock)?;
        }
        Ok(LockAnswer::Released)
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

fn target_of(at: &RowAt) -> LockTarget {
    LockTarget::row(&at.table, at.row.as_uuid())
}

/// A renew that panicked leaves the session usable.
fn session(held: &HeldLock) -> MutexGuard<'_, RowLockSession> {
    held.session.lock().unwrap_or_else(PoisonError::into_inner)
}
