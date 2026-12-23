//! Who runs the independent jobs of a computation (#4138). A computation
//! names its jobs; the shell that asks for it owns the threads and says how
//! many there are (ADR-0006), so this crate starts none.

/// Runs independent jobs, one after the other or at the same time.
pub trait Workers: Sync {
    /// Runs `job` once for each number in `0..count`, in any order, and
    /// returns when all have ended. A job that panics makes the call panic.
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync));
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
