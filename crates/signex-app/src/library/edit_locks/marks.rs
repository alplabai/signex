//! Who holds the rows of a library server library, for the Library Browser's
//! lock marks (#3437, mockup row 222).
//!
//! One request per refresh lists the live row locks ([`list_task`]); the
//! rows another user holds get a lock icon whose tooltip names that user. The
//! caller's own locks are left out, so a row you hold shows nothing. The marks
//! are replaced on every list, so one whose lock was released or expired is
//! gone after the next refresh; there is no timer (v1 refreshes by hand).

use std::collections::HashMap;
use std::path::PathBuf;

use iced::Task;
use signex_library::LibraryError;
use signex_library::ports::{HeldRow, LockAnswer, LockAsk};
use uuid::Uuid;

use super::RowLockMsg;
use crate::app::Message;
use crate::library::access::LibraryAccess;
use crate::library::messages::LibraryMessage;

/// The rows of one library that another user holds, by table and row id.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RowHolders {
    by_row: HashMap<(String, Uuid), String>,
}

impl RowHolders {
    /// The marks of `locks`: only the locks another user holds.
    pub fn from_listed(locks: Vec<HeldRow>) -> Self {
        let by_row = locks
            .into_iter()
            .filter(|lock| !lock.mine)
            .map(|lock| ((lock.at.table, lock.at.row.as_uuid()), lock.holder))
            .collect();
        Self { by_row }
    }

    /// The display name of the user holding the row, if another user does.
    pub fn holder_of(&self, table: &str, row_id: Uuid) -> Option<&str> {
        self.by_row
            .get(&(table.to_owned(), row_id))
            .map(String::as_str)
    }
}

/// List the live row locks of the library at `path` on the blocking pool. The
/// reply carries `generation`, so a list overtaken by a newer one is dropped.
pub(crate) fn list_task(library: LibraryAccess, path: PathBuf, generation: u64) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || listed(&library))
                .await
                .map_err(|join_error| format!("listing the locks failed: {join_error}"))
                .and_then(|listed| listed.map_err(|error| error.to_string()))
        },
        move |result| {
            Message::Library(LibraryMessage::Lock(RowLockMsg::Listed {
                path,
                generation,
                result,
            }))
        },
    )
}

fn listed(library: &LibraryAccess) -> Result<Vec<HeldRow>, LibraryError> {
    match library.lock(LockAsk::List)? {
        LockAnswer::Listed(rows) => Ok(rows),
        _ => Err(LibraryError::Backend(
            "the library store answered something else".into(),
        )),
    }
}
