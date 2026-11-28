//! A Typst compile on a thread of its own, with a time limit and a large
//! stack (#3020, #3248). Typst cannot be interrupted, so a compile still
//! running at its limit is left behind: the caller answers at once, the
//! process can exit, and the thread ends with its loop. An [`Overdue`]
//! counts the ones left behind, so a caller can refuse to start more while
//! too many still spin.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

/// The stack a compile runs on: Typst recurses deeply on nested content.
pub(crate) const COMPILE_STACK: usize = 64 * 1024 * 1024;

/// How many compiles passed their limit and are still running.
#[derive(Debug, Default)]
pub(crate) struct Overdue(AtomicUsize);

impl Overdue {
    pub(crate) fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// How a bounded run ended.
pub(crate) enum Bounded<T> {
    /// The work finished within its limit.
    Done(T),
    /// The limit passed first; the thread was left behind.
    Stopped,
    /// No thread could be started.
    NoThread,
}

const RUNNING: u8 = 0;
const FINISHED: u8 = 1;
const LEFT: u8 = 2;

/// Run `work` on a thread named `name` with [`COMPILE_STACK`], waiting at
/// most `limit`. A run left behind is counted in `overdue` until its thread
/// ends.
pub(crate) fn run_bounded<T: Send + 'static>(
    name: &str,
    limit: Duration,
    overdue: Option<Arc<Overdue>>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Bounded<T> {
    let (sent, received) = std::sync::mpsc::channel();
    let state = Arc::new(AtomicU8::new(RUNNING));
    let (state_in, overdue_in) = (state.clone(), overdue.clone());
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .stack_size(COMPILE_STACK)
        .spawn(move || {
            let _gone = sent.send(work());
            if state_in.swap(FINISHED, Ordering::SeqCst) == LEFT
                && let Some(overdue) = overdue_in
            {
                overdue.0.fetch_sub(1, Ordering::SeqCst);
            }
        });
    if spawned.is_err() {
        return Bounded::NoThread;
    }
    match received.recv_timeout(limit) {
        Ok(done) => Bounded::Done(done),
        Err(_) => {
            let left = state
                .compare_exchange(RUNNING, LEFT, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok();
            if left && let Some(overdue) = overdue {
                overdue.0.fetch_add(1, Ordering::SeqCst);
            }
            Bounded::Stopped
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_past_its_limit_is_counted_until_its_thread_ends() {
        let overdue = Arc::new(Overdue::default());
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let stopped = run_bounded(
            "probe",
            Duration::from_millis(50),
            Some(overdue.clone()),
            move || wait.recv().is_ok(),
        );
        assert!(matches!(stopped, Bounded::Stopped));
        assert_eq!(overdue.count(), 1);
        release.send(()).expect("the thread waits");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while overdue.count() != 0 && std::time::Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert_eq!(overdue.count(), 0, "the ended thread is not counted");
        let done = run_bounded(
            "probe",
            Duration::from_secs(10),
            Some(overdue.clone()),
            || 7,
        );
        assert!(matches!(done, Bounded::Done(7)));
        assert_eq!(overdue.count(), 0);
    }
}
