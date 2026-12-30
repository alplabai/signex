//! The messages of the edit-lock flow, folded into `LibraryMessage::Lock`.

use signex_library::ComponentRow;
use signex_library::ports::HeldRow;

use super::{Held, OpenLock, TickOutcome};
use crate::library::access::OpenAt;
use crate::library::state::EditorAddress;

/// What the open of a row on a library server found.
#[derive(Debug, Clone)]
pub struct OpenedRow {
    pub address: EditorAddress,
    /// The library it was opened in, kept open in the store until this lands.
    pub(crate) at: OpenAt,
    /// The row as stored, or why it could not be read.
    pub row: Result<Box<ComponentRow>, String>,
    pub lock: OpenLock,
}

/// Edit-lock events. Past tense, like the rest of the library messages.
#[derive(Debug, Clone)]
pub enum RowLockMsg {
    /// A row's lock was asked for and the row read, off the UI thread.
    Opened(Box<OpenedRow>),
    /// The renew timer fired.
    Ticked,
    /// One lock's renew finished.
    Renewed {
        address: EditorAddress,
        outcome: TickOutcome,
    },
    /// The live row locks of a library server library came back, after a
    /// refresh (#3437); `generation` orders lists of the same library.
    Listed {
        path: std::path::PathBuf,
        generation: u64,
        result: Result<Vec<HeldRow>, String>,
    },
    /// A lock was given up; `Err` says why it may linger until it expires.
    Released {
        held: Held,
        result: Result<(), String>,
    },
}
