//! The shell's effect runner for pure work (#3522): a job that reads no
//! file, owns its data and changes no state runs on the blocking pool, so
//! `update` never waits for it. Its threads are shell-own (ADR-0006, "One
//! IO path"); the job's own IO, if it had any, would still be the job's.
//! A job that does read files runs through [`run_job`]: the same pool, its
//! IO still counted in the job's own fns.

/// Run `job` on the blocking pool. A worker that panicked or was cancelled
/// comes back as text, so the caller can say so. Polled with no Tokio
/// runtime (a test that polls a task by hand, #3992) it runs on a thread of
/// its own instead of panicking for want of one.
pub(crate) async fn run_pure<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    // A unit test's own config root goes with the job (#4133).
    #[cfg(test)]
    let job = crate::config_root::scoped::carry(job);
    if tokio::runtime::Handle::try_current().is_err() {
        return run_on_thread(job).await;
    }
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|error| format!("the background task failed: {error}"))
}

/// Run `job`, which does IO of its own, on the blocking pool (the STEP
/// export reads its parts' model files, #2498). Only the thread is the
/// shell's: the job's IO stays where the census counts it, in the job's own
/// fns. It runs as [`run_pure`] does; the two names keep a job that does
/// IO apart from one that does none at the call site.
pub(crate) async fn run_job<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    run_pure(job).await
}

/// Run each of `jobs` on a thread of its own and wait for all of them, so
/// one that waits long holds none of the others back (the quit's journal
/// flush, one job per project, #4223). Every job has ended when this
/// returns: no thread outlives it. A job that panicked comes back as text.
pub(crate) fn run_side_by_side<'a, T: Send, F: FnOnce() -> T + Send + 'a>(
    jobs: Vec<F>,
) -> Vec<Result<T, String>> {
    std::thread::scope(|scope| {
        let running: Vec<_> = jobs.into_iter().map(|job| scope.spawn(job)).collect();
        (running.into_iter())
            .map(|thread| {
                (thread.join()).map_err(|_| "the background task failed: it panicked".to_string())
            })
            .collect()
    })
}

/// [`run_pure`] with no runtime: the job's thread sends its answer back.
async fn run_on_thread<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    use crate::ignore::IgnoreResult as _;
    let (answer, answered) = iced::futures::channel::oneshot::channel();
    // ast-grep-ignore: no-raw-spawn (only with no Tokio runtime, a task polled by hand in a test, #3992; the app always has one and uses spawn_blocking)
    std::thread::spawn(move || {
        answer.send(job()).ignore("the waiting future was dropped");
    });
    answered
        .await
        .map_err(|_| "the background task failed: its thread stopped without an answer".into())
}

#[cfg(test)]
mod tests {
    /// #3992: with no Tokio runtime on the thread (a plain `#[test]`), the
    /// job still runs off the calling thread and answers.
    #[test]
    fn a_job_runs_with_no_runtime_on_the_thread() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let caller = std::thread::current().id();
        let ran_on =
            futures::executor::block_on(super::run_job(move || std::thread::current().id()));
        assert_ne!(ran_on, Ok(caller));
        assert!(ran_on.is_ok());
    }

    /// Jobs run side by side: the first waits for what the second sends,
    /// which run one after the other would never end. A panic is text.
    #[test]
    fn jobs_side_by_side_do_not_wait_on_each_other() {
        let (sent, received) = std::sync::mpsc::channel::<u8>();
        let jobs: Vec<Box<dyn FnOnce() -> Option<u8> + Send>> = vec![
            Box::new(move || {
                received
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .ok()
            }),
            Box::new(move || sent.send(7).ok().map(|()| 0)),
            Box::new(|| panic!("boom")),
        ];

        let answers = super::run_side_by_side(jobs);

        assert_eq!(answers[0], Ok(Some(7)));
        assert_eq!(answers[1], Ok(Some(0)));
        assert!(answers[2].is_err());
    }

    /// A job that panics comes back as text, as it does on the pool.
    #[test]
    fn a_panicking_job_with_no_runtime_comes_back_as_text() {
        let answer = futures::executor::block_on(super::run_pure(|| -> u8 { panic!("boom") }));
        assert!(answer.is_err());
    }
}
