//! Who runs the independent jobs of a computation (#4138). A computation
//! names its jobs; the shell that asks for it owns the threads and says how
//! many there are (ADR-0006), so this crate starts none.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// Runs independent jobs, one after the other or at the same time.
pub trait Workers: Sync {
    /// Runs `job` once for each number in `0..count`, in any order, and
    /// returns when all have ended. A job that panics makes the call panic.
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync));
}

/// What `job` gives for each number in `0..count`, in number order whatever
/// order `workers` ended them in. A job `workers` left out is run here, so
/// the list is never short.
pub fn results_on<T: Send>(
    workers: &dyn Workers,
    count: usize,
    job: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let done = Mutex::new(BTreeMap::new());
    workers.run(count, &|at| {
        let result = job(at);
        done.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(at, result);
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    (0..count)
        .map(|at| done.remove(&at).unwrap_or_else(|| job(at)))
        .collect()
}

/// Runs every job on the calling thread, in order: the reference the other
/// workers are compared with.
#[derive(Debug, Clone, Copy, Default)]
pub struct OneWorker;

impl Workers for OneWorker {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        (0..count).for_each(job);
    }
}
