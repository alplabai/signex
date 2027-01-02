//! Opening a row of a library-server library: take its lock, read it.

use iced::Task;
use signex_library::LibraryError;
use signex_library::ports::{LockAnswer, LockAsk};

use super::{Held, OpenedRow, RowLockMsg, TakerAccess};
use crate::app::Message;
use crate::library::access::LibraryAccess;
use crate::library::messages::LibraryMessage;
use crate::library::state::EditorAddress;
use crate::library::writes::Turn;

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

/// An open of the row at `address`: the way to its lock, as the subject that
/// opens it, and the way to read it.
pub(crate) struct RowOpen {
    pub address: EditorAddress,
    pub taker: TakerAccess,
    /// The row has an unsaved draft without a tab: it is shown also when the
    /// row cannot be read, so its lock is then the landing's to keep.
    pub is_draft_held: bool,
    pub library: LibraryAccess,
    /// Its place behind a release of the row still on its way.
    pub turn: Turn,
}

fn take(taker: &TakerAccess) -> OpenLock {
    match (taker.library).lock(LockAsk::Take(taker.held.row().clone())) {
        Ok(LockAnswer::Held) => OpenLock::Held(taker.held.clone()),
        Ok(LockAnswer::HeldBy { holder }) | Err(LibraryError::Locked { holder, .. }) => {
            OpenLock::Refused { holder }
        }
        Ok(_) => OpenLock::Unavailable("the library store answered something else".into()),
        Err(error) => OpenLock::Unavailable(error.to_string()),
    }
}

/// Take the lock on the row, then read the row, so what the editor shows is
/// what it holds. Waits for the server.
fn open_blocking(open: &RowOpen) -> OpenedRow {
    let RowOpen {
        address,
        taker,
        is_draft_held,
        library,
        turn,
    } = open;
    turn.wait();
    let mut lock = take(taker);
    let row = library
        .read_row(&address.table, address.row_id)
        .map(Box::new)
        .map_err(|error| error.to_string());
    // No editor opens, so nothing would ever give the lock up.
    if row.is_err() && !is_draft_held && matches!(lock, OpenLock::Held(_)) {
        // A failed release is reported, not retried: the lock lapses.
        if let Err(error) = taker.release() {
            tracing::warn!(target: "signex::library", row = %taker.held.label(), %error, "row lock release failed; it lapses on the server");
        }
        lock = OpenLock::Unavailable("the row could not be read".into());
    }
    OpenedRow {
        address: address.clone(),
        at: taker.held.at().clone(),
        row,
        lock,
    }
}

/// Open the row on the blocking pool.
pub(crate) fn open_task(open: RowOpen) -> Task<Message> {
    let failed = (open.address.clone(), open.taker.held.at().clone());
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || open_blocking(&open))
                .await
                .unwrap_or_else(|join_error| OpenedRow {
                    address: failed.0,
                    at: failed.1,
                    row: Err(format!("opening the row failed: {join_error}")),
                    lock: OpenLock::Unavailable("the open did not finish".into()),
                })
        },
        |opened| Message::Library(LibraryMessage::Lock(RowLockMsg::Opened(Box::new(opened)))),
    )
}
