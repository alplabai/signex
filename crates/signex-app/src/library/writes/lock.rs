//! Row writes to a library-server library take the row's edit lock.
//!
//! The write funnel ([`super::spawn`]) is the one place the CLI, an agent and
//! the browser reach a library write through, so the lock is taken here: one
//! acquire, the write, one release (`with_row_lock`). A row this adapter
//! already holds a lock on (an editor session's) is written under that lock
//! as it is: taking it again would release it at the end and end the session.
//! Local libraries are not touched.

use std::sync::Arc;

use signex_library::adapters::database::{DatabaseAdapter, LockTarget, with_row_lock};
use signex_library::{LibraryAdapter, LibraryError, RowId};
use uuid::Uuid;

use super::{WriteFailure, WriteKind};
use crate::library::state::LibraryState;

/// The typed server adapter and the row a write needs the lock of.
pub(super) struct RowGuard {
    adapter: Arc<DatabaseAdapter>,
    target: LockTarget,
}

/// The guard for `kind`, when the library is a Database library and the write
/// is a write of one existing row. A row being added is not on the server
/// yet, so there is nothing to lock; table writes lock no row.
pub(super) fn guard_for(
    state: &LibraryState,
    library_id: Uuid,
    kind: &WriteKind,
) -> Option<RowGuard> {
    let target = target_of(kind)?;
    let adapter = state.database.adapter_of(&state.set, library_id)?;
    Some(RowGuard {
        adapter: Arc::clone(adapter),
        target,
    })
}

fn target_of(kind: &WriteKind) -> Option<LockTarget> {
    match kind {
        WriteKind::RowDeleted { table, row_id }
        | WriteKind::CellSaved { table, row_id, .. }
        | WriteKind::RowCommand { table, row_id, .. } => {
            Some(LockTarget::row(table, row_id.as_uuid()))
        }
        WriteKind::ModalRowSaved { address }
        | WriteKind::BrowserRowBound { address, .. }
        | WriteKind::PreviewRowBound { address, .. }
        | WriteKind::PreviewRowSaved { address, .. } => {
            Some(LockTarget::row(&address.table, address.row_id.as_uuid()))
        }
        WriteKind::RowCreated { .. }
        | WriteKind::TableCreated { .. }
        | WriteKind::TableRenamed { .. }
        | WriteKind::TableDeleted { .. } => None,
    }
}

/// Run `write`, under the row's lock when `guard` asks for one and this
/// adapter does not hold it already. A row the server does not know (a first
/// write of a draft) has no lock to take and is written as it is.
pub(super) fn run_guarded<T>(
    guard: Option<&RowGuard>,
    write: impl FnOnce() -> Result<T, LibraryError>,
) -> Result<T, LibraryError> {
    let Some(guard) = guard else { return write() };
    if guard.adapter.holds_lock(&guard.target) {
        return write();
    }
    let mut write = Some(write);
    let locked = with_row_lock(&guard.adapter, guard.target.clone(), |_| {
        write.take().map_or_else(
            || Err(LibraryError::Backend("the write ran twice".into())),
            |run| run(),
        )
    });
    match (locked, write) {
        // The acquire failed before the write was taken: write unlocked only
        // when the row really is not on the server yet.
        (Err(LibraryError::NotFound(_)), Some(run)) => match absent(guard) {
            Absent::Yes => run(),
            Absent::No => Err(no_lock("the server has the row but would not lock it")),
            Absent::Unknown(why) => Err(no_lock(&why)),
        },
        (result, _) => result,
    }
}

/// Whether the row of a guard is missing on the server, from a read of it.
enum Absent {
    Yes,
    No,
    Unknown(String),
}

fn absent(guard: &RowGuard) -> Absent {
    let LockTarget::Row { table, row_id } = &guard.target else {
        return Absent::Unknown("it is not a table row".into());
    };
    match guard.adapter.read_row(table, RowId::from_uuid(*row_id)) {
        Err(LibraryError::NotFound(_)) => Absent::Yes,
        Ok(_) => Absent::No,
        Err(error) => Absent::Unknown(format!("the row could not be read ({error})")),
    }
}

fn no_lock(why: &str) -> LibraryError {
    LibraryError::Backend(format!("could not take the row lock: {why}"))
}

/// The failure a write reports. A row held by someone else is refused naming
/// the holder, as a plain refusal and not as a stale row.
pub(super) fn failure(error: &LibraryError, guard: Option<&RowGuard>) -> WriteFailure {
    match (error, guard) {
        (LibraryError::Locked { holder, .. }, Some(guard)) => WriteFailure {
            reason: format!("{} is being edited by {holder}", guard.target),
            row_changed: false,
        },
        _ => WriteFailure::of(error),
    }
}
