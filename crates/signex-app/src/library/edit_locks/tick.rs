//! Keeping the locks of the open rows alive.
//!
//! A timer asks every held lock to renew; the session renews only when its
//! interval is due, so a short timer costs no request. The renew is blocking
//! HTTP and runs on the pool, holding the session's mutex while it does. Save
//! never takes that mutex.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use iced::{Subscription, Task};
use signex_library::LibraryError;
use signex_library::adapters::database::RowLockSession;

use super::{RowLockMsg, lock_session};
use crate::app::Message;
use crate::library::messages::LibraryMessage;
use crate::library::state::{EditorAddress, LibraryState};

/// How often held locks are looked at. A lock renews every third of its
/// lifetime, so this only bounds how late a renew or a loss is seen.
pub const TICK_INTERVAL: Duration = Duration::from_secs(5);

/// What one renew attempt found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    /// Still held (renewed, or not due yet).
    Held,
    /// Another user holds the row now.
    Lost { holder: String },
    /// The attempt failed (server unreachable); the next tick tries again.
    Failed(String),
}

/// Tick while at least one lock is held; no timer otherwise.
pub fn subscription(state: &LibraryState) -> Subscription<LibraryMessage> {
    if !state.database.locks.is_ticking() {
        return Subscription::none();
    }
    iced::time::every(TICK_INTERVAL).map(|_| LibraryMessage::Lock(RowLockMsg::Ticked))
}

/// Renew `session` if due at `now`. Blocking IO.
pub fn tick_blocking(session: &Mutex<RowLockSession>, now: Instant) -> TickOutcome {
    match lock_session(session).tick(now) {
        Ok(()) => TickOutcome::Held,
        Err(LibraryError::Locked { holder, .. }) => TickOutcome::Lost { holder },
        Err(error) => TickOutcome::Failed(error.to_string()),
    }
}

/// One renew task per lock that is due.
pub fn renew_due(state: &mut LibraryState) -> Task<Message> {
    let tasks = state
        .database
        .locks
        .due()
        .into_iter()
        .map(|(address, session)| {
            let done = address.clone();
            Task::perform(
                async move {
                    // ast-grep-ignore: no-raw-blocking-spawn (Instant::now on this line is a clock read; census edit rule)
                    tokio::task::spawn_blocking(move || tick_blocking(&session, Instant::now()))
                        .await
                        .unwrap_or_else(|join_error| TickOutcome::Failed(join_error.to_string()))
                },
                move |outcome| renewed(done.clone(), outcome),
            )
        });
    Task::batch(tasks)
}

fn renewed(address: EditorAddress, outcome: TickOutcome) -> Message {
    Message::Library(LibraryMessage::Lock(RowLockMsg::Renewed {
        address,
        outcome,
    }))
}
