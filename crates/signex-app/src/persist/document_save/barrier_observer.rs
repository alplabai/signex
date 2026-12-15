//! Test-only observer of [`SaveBarrier::wait`]: lets a test block until a
//! caller is really waiting, instead of sleeping and hoping it is.

use std::sync::Condvar;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use super::{SaveBarrier, relock};

/// Callers blocked in [`SaveBarrier::wait`], changed only under the ledger's
/// `in_flight` lock, and the signal each arrival sends.
#[derive(Default)]
pub(super) struct WaitObserver {
    waiting: AtomicUsize,
    arrived: Condvar,
}

impl SaveBarrier {
    /// Count a caller that is about to block; call under the `in_flight` lock.
    pub(super) fn arrive(&self, in_flight: usize) -> bool {
        if in_flight == 0 {
            return false;
        }
        self.0.observer.waiting.fetch_add(1, Relaxed);
        self.0.observer.arrived.notify_all();
        true
    }

    pub(super) fn leave(&self, counted: bool) {
        if counted {
            self.0.observer.waiting.fetch_sub(1, Relaxed);
        }
    }

    /// Block until `n` callers are blocked in [`Self::wait`]. The bound only
    /// turns a hang into a panic; it never decides a pass.
    pub fn until_waiting(&self, n: usize) {
        const HANG_BOUND: Duration = Duration::from_secs(30);
        let observer = &self.0.observer;
        let (_in_flight, result) = observer
            .arrived
            .wait_timeout_while(relock(&self.0.in_flight), HANG_BOUND, |_| {
                observer.waiting.load(Relaxed) < n
            })
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(
            !result.timed_out(),
            "never reached the wait: expected {n} caller(s) in SaveBarrier::wait"
        );
    }
}
