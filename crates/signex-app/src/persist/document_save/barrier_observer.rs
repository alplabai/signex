//! Test-only observer of `SaveBarrier::wait`: lets a test block
//! until a caller is really waiting, instead of sleeping and hoping it is.
//! Std only, so it can be a UI-free origin (scripts/uifree-state.txt).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Callers blocked in the barrier's wait, changed only under the lock the
/// barrier waits on, and the signal each arrival sends.
#[derive(Default)]
pub(super) struct WaitObserver {
    waiting: AtomicUsize,
    arrived: Condvar,
}

impl WaitObserver {
    /// Count a caller that is about to block; call under the waited-on lock.
    pub(super) fn arrive(&self, in_flight: usize) -> bool {
        if in_flight == 0 {
            return false;
        }
        self.waiting.fetch_add(1, Relaxed);
        self.arrived.notify_all();
        true
    }

    pub(super) fn leave(&self, counted: bool) {
        if counted {
            self.waiting.fetch_sub(1, Relaxed);
        }
    }

    /// Block until `n` callers have arrived and not left. `lock` is the lock
    /// [`Self::arrive`] is called under. The bound only turns a hang into a
    /// panic; it never decides a pass.
    pub(super) fn until_waiting<G>(&self, lock: &Mutex<G>, n: usize) {
        const HANG_BOUND: Duration = Duration::from_secs(30);
        // A poisoned lock still guards a plain counter.
        let guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let (_guard, result) = self
            .arrived
            .wait_timeout_while(guard, HANG_BOUND, |_| self.waiting.load(Relaxed) < n)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(
            !result.timed_out(),
            "never reached the wait: expected {n} caller(s) in SaveBarrier::wait"
        );
    }
}
