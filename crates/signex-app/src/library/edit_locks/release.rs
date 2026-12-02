//! Giving locks up: when a row editor closes, and best-effort at quit.
//!
//! A lock that is not released ends at its lifetime on the server, so a failed
//! release is reported, not retried.

use std::time::Duration;

use iced::Task;

use super::{Held, RowLockMsg};
use crate::app::Message;
use crate::library::messages::LibraryMessage;

/// How long quit waits for the releases.
const QUIT_RELEASE_WAIT: Duration = Duration::from_secs(5);

impl Held {
    /// What the lock is on, for a Messages line. Never the lock id.
    pub(crate) fn label(&self) -> String {
        self.lock.target().to_string()
    }
}

/// Release each lock on the blocking pool, one task per lock.
pub fn release_task(released: Vec<Held>) -> Task<Message> {
    Task::batch(released.into_iter().map(|held| {
        Task::perform(
            async move {
                let row = held.label();
                let result = tokio::task::spawn_blocking(move || held.release())
                    .await
                    .map_err(|join_error| join_error.to_string())
                    .and_then(|result| result.map_err(|error| error.to_string()));
                (row, result)
            },
            |(row, result)| {
                Message::Library(LibraryMessage::Lock(RowLockMsg::Released { row, result }))
            },
        )
    }))
}

/// Release every lock before the app exits, then run `next`. Bounded by
/// [`QUIT_RELEASE_WAIT`]: a server that does not answer must not hold quit.
pub fn release_all_then(released: Vec<Held>, next: Task<Message>) -> Task<Message> {
    if released.is_empty() {
        return next;
    }
    Task::perform(
        async move {
            let release = tokio::task::spawn_blocking(move || {
                for held in &released {
                    let _ = held.release();
                }
            });
            // The locks lapse on their own when this gives up.
            let _ = tokio::time::timeout(QUIT_RELEASE_WAIT, release).await;
        },
        |()| Message::noop(),
    )
    .chain(next)
}
