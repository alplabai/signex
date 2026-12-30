//! Keeping the locks of the open rows alive.
//!
//! A timer asks the library store to renew every held lock; the store asks
//! the server only when one is due, so a short timer costs no request. The
//! renew waits for the server and runs on the pool. Save never waits for it.

use std::time::Duration;

use iced::{Subscription, Task};
use signex_library::LibraryError;
use signex_library::ports::{LockAnswer, LockAsk};

use super::{RowLockMsg, TakerAccess};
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

/// Renew the lock if it is due. Waits for the server.
pub(crate) fn tick_blocking(taker: &TakerAccess) -> TickOutcome {
    match (taker.library).lock(LockAsk::Renew(taker.held.row().clone())) {
        Ok(LockAnswer::Held) => TickOutcome::Held,
        Ok(LockAnswer::HeldBy { holder }) | Err(LibraryError::Locked { holder, .. }) => {
            TickOutcome::Lost { holder }
        }
        Ok(_) => TickOutcome::Failed("the library store answered something else".into()),
        Err(error) => TickOutcome::Failed(error.to_string()),
    }
}

/// One renew task per lock in `due`.
pub(crate) fn renew_task(due: Vec<(EditorAddress, TakerAccess)>) -> Task<Message> {
    Task::batch(due.into_iter().map(|(address, taker)| {
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || tick_blocking(&taker))
                    .await
                    .unwrap_or_else(TickOutcome::Failed)
            },
            move |outcome| renewed(address, outcome),
        )
    }))
}

fn renewed(address: EditorAddress, outcome: TickOutcome) -> Message {
    Message::Library(LibraryMessage::Lock(RowLockMsg::Renewed {
        address,
        outcome,
    }))
}
