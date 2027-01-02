//! The wall clock as a host port (#2431, the time a domain crate never
//! reads): the date and time the computed strings print (`${CurrentDate}`,
//! `${CurrentTime}`, an empty title-block Date) and the date a watermark's
//! revision line carries. The runtime layer reads it; `view` and the core
//! read the stamp it left in state. A test pins it with [`Clock::Fixed`],
//! which also ends every [`Clock::sleep`] at once (#3619). Also the
//! monotonic [`TimeLimit`] a bounded wait counts down on, and the
//! [`Stopwatch`] that measures a run.

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

/// A time limit on the monotonic clock, for a wait bounded across several
/// steps: setting the wall clock back does not lengthen it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TimeLimit(Instant);

impl TimeLimit {
    /// A limit that ends `limit` from now.
    pub(crate) fn starting(limit: Duration) -> Self {
        Self(Instant::now() + limit)
    }

    /// The time left before it ends; zero once it has.
    pub(crate) fn left(&self) -> Duration {
        self.0.saturating_duration_since(Instant::now())
    }

    /// When it ends, on the monotonic clock: what a port that holds a time
    /// against its own clock is given (a journal append's cutoff).
    pub(crate) fn ends_at(&self) -> Instant {
        self.0
    }
}

/// How long something has been running, on the monotonic clock: setting the
/// wall clock does not change it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stopwatch(Instant);

impl Stopwatch {
    /// Started now.
    pub(crate) fn start() -> Self {
        Self(Instant::now())
    }

    /// The time since the start.
    pub(crate) fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
}

/// Where the app's wall-clock reads come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Hash)]
pub enum Clock {
    /// The system's local time.
    #[default]
    System,
    /// One instant, for a run that must print the same date every day.
    Fixed(DateTime<Local>),
}

impl Clock {
    /// The time now, by this clock.
    pub fn now(&self) -> DateTime<Local> {
        match self {
            Clock::System => Local::now(),
            Clock::Fixed(at) => *at,
        }
    }

    /// Wait `duration` by this clock: real time on the system clock, no
    /// time at all on a fixed one. The timers a subscription waits on (the
    /// agent approval line's answer guard and timeout) wait through it, so
    /// a test decides their time.
    pub async fn sleep(self, duration: std::time::Duration) {
        if let Clock::Fixed(_) = self {
            return;
        }
        sleep(duration).await;
    }
}

/// Wait `duration` of real time, the timer every `update` task waits on (a
/// save debounce, a toast). Inside a Tokio runtime (the app, `TaskDriver`) it
/// is Tokio's timer. A future polled with no runtime (a test that polls a
/// task by hand under plain `cargo test`, #3992) waits on a thread instead
/// of panicking for want of a reactor. The check runs at the first poll.
pub(crate) async fn sleep(duration: std::time::Duration) {
    if tokio::runtime::Handle::try_current().is_ok() {
        tokio::time::sleep(duration).await;
    } else {
        sleep_on_thread(duration).await;
    }
}

/// The reactor-free wait: a thread sleeps, then wakes the waiting future. A
/// future dropped first leaves its thread asleep until `duration` ends; one
/// thread per wait is fine for the test-only path this is (the app always
/// has a runtime).
async fn sleep_on_thread(duration: std::time::Duration) {
    use crate::ignore::IgnoreResult as _;
    let (elapsed, waited) = iced::futures::channel::oneshot::channel::<()>();
    // ast-grep-ignore: no-raw-spawn (only with no Tokio runtime, a task polled by hand in a test, #3992; the app always has one and uses Tokio's timer)
    std::thread::spawn(move || {
        std::thread::sleep(duration);
        elapsed.send(()).ignore("the waiting future was dropped");
    });
    waited
        .await
        .ignore("the timer thread ends only after it sent");
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use iced::futures::FutureExt as _;

    use super::TimeLimit;

    /// A time limit starts at no more than its length, and is zero (not a
    /// panic) once it has passed.
    #[test]
    fn a_time_limit_counts_down_to_zero() {
        let limit = Duration::from_secs(10);
        assert!(TimeLimit::starting(limit).left() <= limit);
        let ended = TimeLimit::starting(Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(ended.left(), Duration::ZERO);
    }

    /// #3992: with no Tokio runtime on the thread (a plain `#[test]`), the
    /// timer neither panics nor ends early, and it does end.
    #[test]
    fn sleep_with_no_runtime_waits_on_a_thread() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let wait = Duration::from_millis(30);
        let started = Instant::now();
        let mut timer = Box::pin(super::sleep(wait));
        assert!((&mut timer).now_or_never().is_none(), "not yet elapsed");
        futures::executor::block_on(timer);
        assert!(started.elapsed() >= wait);
    }

    /// Inside a runtime the timer is still Tokio's: a runtime built without
    /// timers refuses it, which a thread-backed wait would not.
    #[test]
    #[should_panic(expected = "timers are disabled")]
    fn sleep_in_a_runtime_is_the_tokio_timer() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        runtime.block_on(super::sleep(Duration::from_millis(1)));
    }

    /// And with timers on, it ends after the wait.
    #[test]
    fn sleep_in_a_runtime_waits() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("a runtime");
        let wait = Duration::from_millis(20);
        let started = Instant::now();
        runtime.block_on(super::sleep(wait));
        assert!(started.elapsed() >= wait);
    }
}
