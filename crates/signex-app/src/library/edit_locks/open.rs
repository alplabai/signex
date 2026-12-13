//! Opening a row of a library-server library: take its lock, read it.

use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use signex_library::adapters::database::{DatabaseAdapter, RowLockSession};
use signex_library::{LibraryAdapter, LibraryError};

use super::{Held, OpenedRow, RowLockMsg, target_of};
use crate::app::Message;
use crate::library::messages::LibraryMessage;
use crate::library::state::EditorAddress;

/// What taking the lock came to.
#[derive(Debug, Clone)]
pub enum OpenLock {
    /// This editor holds the lock.
    Held(Held),
    /// Another user holds the row.
    Refused { holder: String },
    /// The server could not say (unreachable, unknown row). The row opens as
    /// it is; every write still takes the lock for itself.
    Unavailable(String),
}

/// Take the lock on the row at `address`, then read the row, so what the
/// editor shows is what it holds. Blocking IO.
pub fn open_blocking(
    adapter: &Arc<DatabaseAdapter>,
    address: &EditorAddress,
    now: Instant,
) -> OpenedRow {
    let started = RowLockSession::start(Arc::clone(adapter), target_of(address), None, now);
    let mut lock = match started {
        Ok(session) => OpenLock::Held(Held::new(Arc::clone(adapter), session)),
        Err(LibraryError::Locked { holder, .. }) => OpenLock::Refused { holder },
        Err(error) => OpenLock::Unavailable(error.to_string()),
    };
    let row = adapter
        .read_row(&address.table, address.row_id)
        .map(Box::new)
        .map_err(|error| error.to_string());
    // No editor opens, so nothing would ever give the lock up.
    if row.is_err()
        && let OpenLock::Held(held) = &lock
    {
        // A failed release is reported, not retried: the lock lapses.
        if let Err(error) = held.release() {
            tracing::warn!(target: "signex::library", row = %held.label(), %error, "row lock release failed; it lapses on the server");
        }
        lock = OpenLock::Unavailable("the row could not be read".into());
    }
    OpenedRow {
        address: address.clone(),
        row,
        lock,
    }
}

/// [`open_blocking`] on the blocking pool.
pub fn open_task(adapter: Arc<DatabaseAdapter>, address: EditorAddress) -> Task<Message> {
    Task::perform(
        async move {
            let failed = address.clone();
            // ast-grep-ignore: no-raw-blocking-spawn (Instant::now on this line is a clock read; census edit rule)
            tokio::task::spawn_blocking(move || open_blocking(&adapter, &address, Instant::now()))
                .await
                .unwrap_or_else(|join_error| OpenedRow {
                    address: failed,
                    row: Err(format!("opening the row failed: {join_error}")),
                    lock: OpenLock::Unavailable("the open did not finish".into()),
                })
        },
        |opened| Message::Library(LibraryMessage::Lock(RowLockMsg::Opened(Box::new(opened)))),
    )
}
