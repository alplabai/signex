//! The stop of an edit's check (#4300): set once a newer edit of the same
//! board made the answer the check waits for stale, read by the check
//! between its steps (`Workers::stopped`), so the workers go to the newer
//! one. Each check has its own, kept with its ticket
//! (`agent::owed_copper`); a stopped check lands as a failed one, and its
//! answer is the stale one it would have had anyway.

use std::sync::atomic::{AtomicBool, Ordering};

use signex_drc::Workers;

/// One check's stop.
#[derive(Debug, Default)]
pub(crate) struct CheckStop {
    stopped: AtomicBool,
    /// How many times the check asked (tests only).
    #[cfg(test)]
    asked: std::sync::atomic::AtomicUsize,
}

impl CheckStop {
    /// The check stops at its next step.
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Whether the check is to stop.
    pub(crate) fn is_set(&self) -> bool {
        #[cfg(test)]
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.stopped.load(Ordering::Relaxed)
    }

    /// Whether it was set, not counted as an ask (tests only).
    #[cfg(test)]
    pub(crate) fn was_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// How many times the check asked whether to stop (tests only): one
    /// per step it reached.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> usize {
        self.asked.load(Ordering::Relaxed)
    }
}

/// `workers` that say stop when `stop` is set.
pub(crate) struct Stoppable<'a> {
    pub(crate) workers: &'a dyn Workers,
    pub(crate) stop: &'a CheckStop,
}

impl Workers for Stoppable<'_> {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        self.workers.run(count, job);
    }

    fn stopped(&self) -> bool {
        self.stop.is_set()
    }
}
