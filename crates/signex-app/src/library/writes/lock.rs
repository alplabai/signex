//! Row writes to a library-server library take the row's edit lock.
//!
//! The write funnel ([`super::spawn`]) is the one place the CLI, an agent and
//! the browser reach a library write through, so the lock is asked for here,
//! before the write's first read: one acquire, the write, one release. A row
//! an editor session already holds is written under that lock as it is:
//! taking it again would release it at the end and end the session. Local
//! libraries are not touched.

use signex_library::LibraryError;
use signex_library::ports::RowAt;

use super::{WriteFailure, WriteKind};
use crate::library::access::LibraryAccess;

/// The existing row a write of `kind` changes. A row being added is not on
/// the server yet, so there is nothing to lock; table writes lock no row.
pub(super) fn row_of(kind: &WriteKind) -> Option<RowAt> {
    let (table, row) = match kind {
        WriteKind::RowDeleted { table, row_id }
        | WriteKind::CellSaved { table, row_id, .. }
        | WriteKind::RowCommand { table, row_id, .. } => (table, row_id),
        WriteKind::ModalRowSaved { address }
        | WriteKind::BrowserRowBound { address, .. }
        | WriteKind::PreviewRowBound { address, .. }
        | WriteKind::PreviewRowSaved { address, .. } => (&address.table, &address.row_id),
        WriteKind::RowCreated { .. }
        | WriteKind::TableCreated { .. }
        | WriteKind::TableRenamed { .. }
        | WriteKind::TableDeleted { .. } => return None,
    };
    Some(RowAt {
        table: table.clone(),
        row: *row,
    })
}

/// Run `write`, holding `row` for it when `library` is on a library server.
/// A row the server does not know (a first write of a draft) has no lock to
/// take and is written as it is. A release that fails is logged and dropped:
/// the write is done, and the server ends the lock at its TTL.
pub(super) fn run_guarded<T>(
    library: &LibraryAccess,
    row: Option<&RowAt>,
    write: impl FnOnce() -> Result<T, LibraryError>,
) -> Result<T, LibraryError> {
    let Some(row) = row.filter(|_| library.is_on_server()) else {
        return write();
    };
    let has_to_end = library.hold_for_write(row)?;
    let written = write();
    if has_to_end && let Err(error) = library.end_write_of(row) {
        tracing::warn!(
            target: "signex::library",
            row = %label(row),
            %error,
            "row lock release after a write failed; it lapses on the server"
        );
    }
    written
}

/// What a lock is on, for a message. Never a lock id.
pub(crate) fn label(row: &RowAt) -> String {
    format!("row {}/{}", row.table, row.row.as_uuid())
}

/// The failure a write reports. A row held by someone else is refused naming
/// the holder, as a plain refusal and not as a stale row.
pub(super) fn failure(
    error: &LibraryError,
    library: &LibraryAccess,
    row: Option<&RowAt>,
) -> WriteFailure {
    match (error, row) {
        (LibraryError::Locked { holder, .. }, Some(row)) if library.is_on_server() => {
            WriteFailure {
                reason: format!("{} is being edited by {holder}", label(row)),
                row_changed: false,
            }
        }
        _ => WriteFailure::of(error),
    }
}
