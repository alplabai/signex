//! The shell's effect runner for pure work (#3522): a job that reads no
//! file, owns its data and changes no state runs on the blocking pool, so
//! `update` never waits for it. Its threads are shell-own (ADR-0006, "One
//! IO path"); the job's own IO, if it had any, would still be the job's.

/// Run `job` on the blocking pool. A worker that panicked or was cancelled
/// comes back as text, so the caller can say so.
pub(crate) async fn run_pure<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|error| format!("the background task failed: {error}"))
}
