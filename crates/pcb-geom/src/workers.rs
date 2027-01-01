//! Who runs the independent jobs of a computation (#4138). A computation
//! names its jobs; the shell that asks for it owns the threads and says how
//! many there are (ADR-0006), so this crate starts none.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};

/// Runs independent jobs, one after the other or at the same time.
pub trait Workers: Sync {
    /// Runs `job` once for each number in `0..count`, in any order, and
    /// returns when all have ended. A job that panics makes the call panic.
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync));

    /// Whether the computation was asked to stop (#4300): one that checks
    /// gives up between its steps, so its answer is no answer. Never, unless
    /// the shell says so.
    fn stopped(&self) -> bool {
        false
    }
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

/// What `first` and `second` give, run at the same time where `workers` can.
/// Either may run jobs on `workers` itself. As in [`results_on`], a job
/// `workers` left out is run here.
pub fn both_on<A: Send + Sync, B: Send + Sync>(
    workers: &dyn Workers,
    first: impl Fn() -> A + Sync,
    second: impl Fn() -> B + Sync,
) -> (A, B) {
    let (a, b) = (OnceLock::new(), OnceLock::new());
    workers.run(2, &|at| {
        if at == 0 {
            a.get_or_init(&first);
        } else {
            b.get_or_init(&second);
        }
    });
    (
        a.into_inner().unwrap_or_else(first),
        b.into_inner().unwrap_or_else(second),
    )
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
