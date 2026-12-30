//! Giving locks up: when a row editor closes, and best-effort at quit.
//!
//! A lock that is not released ends at its lifetime on the server, so a failed
//! release is reported, not retried.

use std::time::Duration;

use iced::Task;

use super::{RowLockMsg, TakerAccess};
use crate::app::Message;
use crate::io_ports::worker::{NoAnswer, run_detached_within, run_job};
use crate::library::messages::LibraryMessage;
use crate::library::writes::Turn;

/// How long quit waits for the releases.
const QUIT_RELEASE_WAIT: Duration = Duration::from_secs(5);

/// Release each lock on the blocking pool, one task per lock, each in its
/// place in the order of its row ([`super::EditLocks::next_turn`]).
pub(crate) fn release_task(released: Vec<(TakerAccess, Turn)>) -> Task<Message> {
    Task::batch(released.into_iter().map(|(taker, turn)| {
        let held = taker.held.clone();
        Task::perform(
            async move {
                let release = move || {
                    turn.wait();
                    taker.release()
                };
                crate::io_ports::worker::run_job(release)
                    .await
                    .and_then(|result| result.map_err(|error| error.to_string()))
            },
            move |result| {
                Message::Library(LibraryMessage::Lock(RowLockMsg::Released { held, result }))
            },
        )
    }))
}

/// Release every lock before the app exits, then run `next`. Bounded by
/// [`QUIT_RELEASE_WAIT`]: a server that does not answer must not hold quit.
pub(crate) fn release_all_then(released: Vec<TakerAccess>, next: Task<Message>) -> Task<Message> {
    if released.is_empty() {
        return next;
    }
    Task::perform(
        async move {
            let release = move || {
                for taker in &released {
                    if let Err(error) = taker.release() {
                        tracing::warn!(target: "signex::library", row = %taker.held.label(), %error, "row lock release at quit failed; it lapses on the server");
                    }
                }
            };
            // The locks lapse on their own when this gives up.
            let waited = run_job(|| run_detached_within(QUIT_RELEASE_WAIT, release)).await;
            if let Ok(Err(NoAnswer::TimedOut)) = waited {
                tracing::warn!(target: "signex::library", "row lock releases at quit timed out; they lapse on the server");
            }
        },
        |()| Message::noop(),
    )
    .chain(next)
}
