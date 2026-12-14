//! What the event loop did, as it did it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use iced::time::Instant;
use iced_debug::timing::{self, Moment};

use super::script::Action;

/// One step as it was sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub at: Instant,
    pub name: Option<&'static str>,
    /// In physical pixels.
    pub action: Action,
    /// The app came to rest before the next one.
    pub settles: bool,
}

/// Cleared once the table is made: the app may run on for hours.
static KEEPS: AtomicBool = AtomicBool::new(true);
static LOG: Mutex<Vec<(Instant, Moment)>> = Mutex::new(Vec::new());

/// Keeps every moment from now on.
pub fn listen() {
    LOG.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reserve(200_000);
    timing::listen(|at, moment| {
        if !KEEPS.load(Ordering::Relaxed) {
            return;
        }
        let mut log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
        log.push((at, moment));
    });
}

/// When the event loop last did something.
pub fn last() -> Option<Instant> {
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    log.last().map(|(at, _)| *at)
}

/// What was kept, and the end of it.
pub fn finish() -> Vec<(Instant, Moment)> {
    KEEPS.store(false, Ordering::Relaxed);
    take()
}

/// What was kept so far.
pub fn take() -> Vec<(Instant, Moment)> {
    std::mem::take(&mut *LOG.lock().unwrap_or_else(PoisonError::into_inner))
}
