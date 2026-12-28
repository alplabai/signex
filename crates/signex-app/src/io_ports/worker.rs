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
    run_reported(job)
        .await
        .map_err(|why| format!("the background task failed: {why}"))
}

/// Run `job` as [`run_job`] does, for a caller that words a failure itself:
/// the error is the pool's own reason, with nothing put before it. A job
/// that started runs to its end even when this future is dropped.
pub(crate) async fn run_reported<T: Send + 'static>(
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
        .map_err(|error| error.to_string())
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

/// Jobs started while [`with_side_jobs`] runs, each on a thread of its own,
/// so one that waits long holds none of the others back (the quit's journal
/// flush, #4223, #4229).
pub(crate) struct SideJobs<'scope, 'env: 'scope> {
    scope: &'scope std::thread::Scope<'scope, 'env>,
}

impl<'scope> SideJobs<'scope, '_> {
    /// Start `job`; its answer goes to `answers`, a panic as text. `false`
    /// when the system refused the thread: the job was dropped unrun and
    /// gave no answer.
    pub(crate) fn spawn<T: Send + 'scope>(
        &self,
        answers: &'scope std::sync::Mutex<Vec<Result<T, String>>>,
        job: impl FnOnce() -> T + Send + 'scope,
    ) -> bool {
        std::thread::Builder::new()
            .spawn_scoped(self.scope, move || {
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job))
                    .map_err(|_| "the background task failed: it panicked".to_string());
                (answers.lock())
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(answer);
            })
            .is_ok()
    }
}

/// Run `body`, which may start [`SideJobs`], and wait for every job it
/// started: no thread outlives this call.
pub(crate) fn with_side_jobs<'env, R>(
    body: impl for<'scope> FnOnce(&SideJobs<'scope, 'env>) -> R,
) -> R {
    std::thread::scope(|scope| body(&SideJobs { scope }))
}

/// Why [`run_detached_within`] has no answer from its job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoAnswer {
    /// The job was still running when the limit ran out.
    TimedOut,
    /// The job panicked.
    Panicked,
    /// The system refused the job's thread: it never ran.
    NotStarted,
}

/// Run `job` on a thread of its own and wait for its answer within
/// `limit`. A job still running then is left to end on its own and holds
/// nothing: not the caller, and not the app's exit (a blocking-pool task
/// would). For a read that may never return (ADR-0008 D4).
pub(crate) fn run_detached_within<T: Send + 'static>(
    limit: std::time::Duration,
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, NoAnswer> {
    use crate::ignore::IgnoreResult as _;
    let (answer, answered) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        answer.send(job()).ignore("the caller stopped waiting");
    });
    if started.is_err() {
        return Err(NoAnswer::NotStarted);
    }
    answered.recv_timeout(limit).map_err(|error| match error {
        std::sync::mpsc::RecvTimeoutError::Timeout => NoAnswer::TimedOut,
        std::sync::mpsc::RecvTimeoutError::Disconnected => NoAnswer::Panicked,
    })
}

/// [`run_reported`] with no runtime: the job's thread sends its answer back.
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
        .map_err(|_| "its thread stopped without an answer".into())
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

        let answers = std::sync::Mutex::new(Vec::new());

        super::with_side_jobs(|side| {
            for job in jobs {
                assert!(side.spawn(&answers, job), "the thread started");
            }
        });

        let answers = answers.into_inner().unwrap();
        assert_eq!(answers.len(), 3);
        assert!(answers.contains(&Ok(Some(7))));
        assert!(answers.contains(&Ok(Some(0))));
        assert!(answers.iter().any(Result::is_err));
    }

    /// A job that panics comes back as text, as it does on the pool.
    #[test]
    fn a_panicking_job_with_no_runtime_comes_back_as_text() {
        let answer = futures::executor::block_on(super::run_pure(|| -> u8 { panic!("boom") }));
        assert!(answer.is_err());
    }

    /// `run_reported` gives the pool's own reason, for a caller that words
    /// the failure itself; the other two name the background task first.
    #[tokio::test]
    async fn a_reported_job_fails_with_the_pools_own_reason() {
        let bare = super::run_reported(|| -> u8 { panic!("boom") }).await;
        let worded = super::run_job(|| -> u8 { panic!("boom") }).await;

        let bare = bare.expect_err("it panicked");
        assert!(bare.starts_with("task "), "{bare}");
        assert!(bare.contains("boom"), "{bare}");
        let worded = worded.expect_err("it panicked");
        assert!(
            worded.starts_with("the background task failed: task "),
            "{worded}"
        );
    }
}
