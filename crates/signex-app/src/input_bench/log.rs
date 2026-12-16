//! What the event loop did, as it did it.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use iced::time::{Duration, Instant};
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

// Globals, not app state: measurements only, and `timing::listen` takes a
// bare `fn`, which cannot hold a reference to the app.
/// Cleared once the table is made: the app may run on for hours.
static KEEPS: AtomicBool = AtomicBool::new(true);
/// Frames given to the screen since the start.
static FRAMES: AtomicUsize = AtomicUsize::new(0);
static LOG: Mutex<Vec<(Instant, Moment)>> = Mutex::new(Vec::new());

/// Keeps every moment from now on.
pub fn listen() {
    LOG.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reserve(200_000);
    timing::listen(|at, moment| {
        if moment == Moment::Presented {
            FRAMES.fetch_add(1, Ordering::Relaxed);
        }
        if !KEEPS.load(Ordering::Relaxed) {
            return;
        }
        let mut log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
        log.push((at, moment));
    });
}

pub fn frames() -> usize {
    FRAMES.load(Ordering::Relaxed)
}

/// Whether the event loop has received an input since `since`. A loop that
/// is stuck in one long piece of work tells nothing, which looks like rest.
pub fn arrived_since(since: Instant) -> bool {
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    log.iter()
        .rev()
        .take_while(|(at, _)| *at >= since)
        .any(|(_, moment)| matches!(moment, Moment::Arrived(_)))
}

/// Whether the event loop rests. It tells of work at the end only, so in a
/// slow build the silence has to be longer than the longest piece so far.
pub fn rests() -> bool {
    const QUIET: Duration = Duration::from_millis(60);
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let recent = log.iter().rev().take(200);
    let longest = recent
        .filter_map(|(_, moment)| match moment {
            Moment::Worked(_, took) => Some(*took),
            _ => None,
        })
        .max();
    let quiet = QUIET + longest.unwrap_or_default() * 3 / 2;
    log.last().is_none_or(|(at, _)| at.elapsed() > quiet)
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

#[cfg(test)]
mod tests {
    use super::*;
    use iced_debug::timing::Input;

    /// A loop stuck in its work tells nothing; only an input received after
    /// the send counts.
    #[test]
    fn an_input_counts_only_when_received_after_the_send() {
        let sent = Instant::now();
        let before = sent - Duration::from_millis(5);
        let after = sent + Duration::from_millis(5);
        LOG.lock().unwrap().extend([
            (before, Moment::Arrived(Input::Pressed)),
            (after, Moment::Presented),
        ]);
        assert!(!arrived_since(sent), "only an older input");
        LOG.lock()
            .unwrap()
            .push((after, Moment::Arrived(Input::Released)));
        assert!(arrived_since(sent));
    }
}
