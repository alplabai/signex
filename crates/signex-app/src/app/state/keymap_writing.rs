//! A Preferences save of the keyboard shortcuts, while its write runs
//! (#2969).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Set when Save starts the write of the keymap working copy, taken when
/// its result arrives. Until then the Keyboard shortcuts page reads as
/// saving, not as unsaved, and its working copy is not reseeded.
#[derive(Debug, Clone, Default)]
pub struct KeymapWriting {
    /// A close was asked for (OK, X, Esc): close Preferences once the write
    /// lands and nothing is left unsaved.
    pub close_after: bool,
    /// The page was discarded while the write ran: reseed it from the live
    /// set once the result is in, whichever it is.
    pub discard_after: bool,
    /// Whether the write has ended, shared with its worker so the quit path
    /// can wait for it (#3340).
    pub ended: WriteEnded,
}

/// A flag the write's worker raises when it ends, whatever way it ends.
#[derive(Debug, Clone, Default)]
pub struct WriteEnded(Arc<AtomicBool>);

impl WriteEnded {
    /// Raised when the returned guard drops: put it in the worker.
    pub fn guard(&self) -> WriteEndedGuard {
        WriteEndedGuard(self.0.clone())
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Block until the write has ended, or `limit` passes. Returns whether
    /// it ended. Call from a blocking worker.
    pub fn wait(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while !self.is_set() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

/// Raises its [`WriteEnded`] on drop.
#[derive(Debug)]
pub struct WriteEndedGuard(Arc<AtomicBool>);

impl Drop for WriteEndedGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
