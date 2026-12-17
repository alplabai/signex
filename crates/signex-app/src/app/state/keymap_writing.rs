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
    /// Discard & Close was pressed while the write ran: reseed the page from
    /// the live set once the result is in, whichever it is. A window
    /// destroyed outside the guarded paths does not set it, so a failed
    /// write keeps the draft for the next open (#3325).
    pub discard_after: bool,
    /// A quit already waited for this write and it did not save: a later
    /// quit (the Exit confirm's Discard All) does not wait for it again
    /// (#3325).
    pub quit_gave_up: bool,
    /// Whether the write has ended, shared with its worker so the quit path
    /// can wait for it (#3340).
    pub ended: WriteEnded,
}

/// How a quit's wait for the keymap write came out (#3325).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteWaited {
    /// The write ended and the file holds the page.
    Saved,
    /// The write ended without saving (refused, failed or panicked).
    Failed,
    /// The write was still running at the wait's limit.
    TimedOut,
}

/// A flag the write's worker raises when it ends, whatever way it ends,
/// and a second one it raises first when the write saved.
#[derive(Debug, Clone, Default)]
pub struct WriteEnded {
    ended: Arc<AtomicBool>,
    saved: Arc<AtomicBool>,
}

impl WriteEnded {
    /// Raised when the returned guard drops: put it in the worker.
    pub fn guard(&self) -> WriteEndedGuard {
        WriteEndedGuard {
            ended: self.ended.clone(),
            saved: self.saved.clone(),
        }
    }

    pub fn is_set(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    /// The write has ended and saved.
    pub fn is_saved(&self) -> bool {
        self.is_set() && self.saved.load(Ordering::SeqCst)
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

    /// [`Self::wait`], saying whether the write that ended saved. Call from
    /// a blocking worker.
    pub fn wait_outcome(&self, limit: Duration) -> WriteWaited {
        if !self.wait(limit) {
            return WriteWaited::TimedOut;
        }
        if self.saved.load(Ordering::SeqCst) {
            WriteWaited::Saved
        } else {
            WriteWaited::Failed
        }
    }
}

/// Raises its [`WriteEnded`] on drop. A worker that panics drops it without
/// [`Self::mark_saved`], which reads as a failed write.
#[derive(Debug)]
pub struct WriteEndedGuard {
    ended: Arc<AtomicBool>,
    saved: Arc<AtomicBool>,
}

impl WriteEndedGuard {
    /// The write saved: call before the guard drops.
    pub fn mark_saved(&self) {
        self.saved.store(true, Ordering::SeqCst);
    }
}

impl Drop for WriteEndedGuard {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::SeqCst);
    }
}
