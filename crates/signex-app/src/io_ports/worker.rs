//! The shell's effect runner for pure work (#3522): a job that reads no
//! file, owns its data and changes no state runs on the blocking pool, so
//! `update` never waits for it. Its threads are shell-own (ADR-0006, "One
//! IO path"); the job's own IO, if it had any, would still be the job's.
//! A job that does read files runs through [`run_job`]: the same pool, its
//! IO still counted in the job's own fns.

/// Run `job` on the blocking pool. A worker that panicked or was cancelled
/// comes back as text, so the caller can say so.
pub(crate) async fn run_pure<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|error| format!("the background task failed: {error}"))
}

/// Run `job`, which does IO of its own, on the blocking pool (the STEP
/// export reads its parts' model files, #2498). Only the thread is the
/// shell's: the job's IO stays where the census counts it, in the job's own
/// fns. A worker that panicked or was cancelled comes back as text, as with
/// [`run_pure`].
pub(crate) async fn run_job<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|error| format!("the background task failed: {error}"))
}
