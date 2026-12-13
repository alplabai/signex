//! A Typst compile on a thread of its own, with a time limit and a large
//! stack (#3020, #3248). Typst cannot be interrupted, so a compile still
//! running at its limit is left behind: the caller answers at once, the
//! process can exit, and the thread ends with its loop. [`Slots`] caps how
//! many such threads run at once: a slot is taken before the thread starts
//! and given back when it ends, overdue or not.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The stack a compile runs on: Typst recurses deeply on nested content.
pub(crate) const COMPILE_STACK: usize = 64 * 1024 * 1024;

/// What [`Slots`] counts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotCount {
    /// Threads started and not yet ended.
    pub running: usize,
    /// Of those, the ones past their limit.
    pub overdue: usize,
    /// How many threads have ended so far: moves whenever a slot frees.
    pub ended: u64,
}

/// At most `max` bounded runs at once. Taking a slot checks and counts in
/// one step under the lock, so callers racing each other never start more.
#[derive(Debug)]
pub(crate) struct Slots {
    max: usize,
    count: Mutex<SlotCount>,
    changed: Condvar,
}

impl Slots {
    pub(crate) fn new(max: usize) -> Self {
        Self {
            max,
            count: Mutex::new(SlotCount::default()),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn max(&self) -> usize {
        self.max
    }

    fn lock(&self) -> MutexGuard<'_, SlotCount> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn count(&self) -> SlotCount {
        *self.lock()
    }

    /// Take a slot. While every slot is held by a run still within its
    /// limit, wait up to `wait` for one to end or pass its limit; when every
    /// holder is overdue, give up at once. `false`: no slot.
    fn take(&self, wait: Duration) -> bool {
        let max = self.max;
        let held = |c: &mut SlotCount| c.running >= max && c.overdue < c.running;
        let (mut count, _) = self
            .changed
            .wait_timeout_while(self.lock(), wait, held)
            .unwrap_or_else(PoisonError::into_inner);
        if count.running >= max {
            return false;
        }
        count.running += 1;
        true
    }

    /// A run passed its limit: counted overdue unless its thread just ended.
    fn left_behind(&self, state: &AtomicU8) {
        let mut count = self.lock();
        let left = state
            .compare_exchange(RUNNING, LEFT, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        if left {
            count.overdue += 1;
        }
        drop(count);
        self.changed.notify_all();
    }

    /// A run's thread ended (or never started).
    fn ended(&self, state: &AtomicU8) {
        let mut count = self.lock();
        if state.swap(FINISHED, Ordering::SeqCst) == LEFT {
            count.overdue = count.overdue.saturating_sub(1);
        }
        count.running = count.running.saturating_sub(1);
        count.ended += 1;
        drop(count);
        self.changed.notify_all();
    }
}

/// How a bounded run ended.
pub(crate) enum Bounded<T> {
    /// The work finished within its limit.
    Done(T),
    /// The limit passed first; the thread was left behind.
    Stopped,
    /// The work panicked: its thread ended without an answer. Carries the
    /// panic's message, so the report can say it (#3080).
    Panicked(String),
    /// Every slot stayed taken: nothing was started.
    Busy,
    /// No thread could be started.
    NoThread,
}

const RUNNING: u8 = 0;
const FINISHED: u8 = 1;
const LEFT: u8 = 2;

/// Gives the slot back when the thread ends, a panic included, or when the
/// thread never starts (the closure holding it is dropped).
struct Held {
    slots: Arc<Slots>,
    state: Arc<AtomicU8>,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.slots.ended(&self.state);
    }
}

/// Run `work` on a thread named `name` with [`COMPILE_STACK`], waiting at
/// most `limit`. With `slots`, the thread starts only once a slot is taken
/// (waiting at most `limit` for one) and holds it until it ends.
pub(crate) fn run_bounded<T: Send + 'static>(
    name: &str,
    limit: Duration,
    slots: Option<Arc<Slots>>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Bounded<T> {
    if let Some(slots) = &slots
        && !slots.take(limit)
    {
        return Bounded::Busy;
    }
    let (sent, received) = std::sync::mpsc::channel();
    let state = Arc::new(AtomicU8::new(RUNNING));
    let held = (slots.clone()).map(|slots| Held {
        slots,
        state: state.clone(),
    });
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .stack_size(COMPILE_STACK)
        .spawn(move || {
            let _held = held;
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            let _gone = sent.send(ran.map_err(|payload| panic_message(payload.as_ref())));
        });
    if spawned.is_err() {
        return Bounded::NoThread;
    }
    match received.recv_timeout(limit) {
        Ok(Ok(done)) => Bounded::Done(done),
        Ok(Err(message)) => Bounded::Panicked(message),
        // A thread that ends unsent is a panic the catch above did not see.
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Bounded::Panicked(String::from("no message"))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            if let Some(slots) = &slots {
                slots.left_behind(&state);
            }
            Bounded::Stopped
        }
    }
}

/// The hint a report of a panicked compile carries: the panic's text, so a
/// person with no console sees it, not only stderr (#3080).
pub(crate) fn panic_hint(message: &str) -> String {
    format!("the compiler stopped with: {message}")
}

/// The text a panic was raised with: a `panic!` with a literal or a
/// formatted message; anything else has none.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        String::from("no message")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(slots: &Slots) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while slots.count().running != 0 && std::time::Instant::now() < deadline {
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_run_past_its_limit_is_counted_until_its_thread_ends() {
        let slots = Arc::new(Slots::new(4));
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let stopped = run_bounded(
            "probe",
            Duration::from_millis(50),
            Some(slots.clone()),
            move || wait.recv().is_ok(),
        );
        assert!(matches!(stopped, Bounded::Stopped));
        assert_eq!(slots.count().overdue, 1);
        release.send(()).expect("the thread waits");
        settle(&slots);
        assert_eq!(slots.count().overdue, 0, "the ended thread is not counted");
        let done = run_bounded("probe", Duration::from_secs(10), Some(slots.clone()), || 7);
        assert!(matches!(done, Bounded::Done(7)));
        settle(&slots);
        assert_eq!(slots.count().overdue, 0);
        assert_eq!(slots.count().ended, 2);
    }

    /// A panic is told apart from a run past its limit, at once, and the
    /// slot frees (#3080).
    #[test]
    fn a_panicking_run_is_reported_as_panicked_not_stopped() {
        let slots = Arc::new(Slots::new(1));
        let started = std::time::Instant::now();
        let run = run_bounded(
            "probe",
            Duration::from_secs(30),
            Some(slots.clone()),
            || -> u8 { panic!("probe panic") },
        );
        assert!(matches!(run, Bounded::Panicked(_)));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "not waited out"
        );
        settle(&slots);
        let count = slots.count();
        assert_eq!((count.running, count.overdue, count.ended), (0, 0, 1));
    }

    /// A panic's message comes back with it, literal or formatted, so the
    /// report names it rather than only stderr (#3080).
    #[test]
    fn a_panicking_run_carries_its_message() {
        let literal = run_bounded("probe", Duration::from_secs(30), None, || -> u8 {
            panic!("probe panic")
        });
        assert!(matches!(&literal, Bounded::Panicked(m) if m == "probe panic"));
        let formatted = run_bounded("probe", Duration::from_secs(30), None, || -> u8 {
            panic!("probe {}", 7)
        });
        assert!(matches!(&formatted, Bounded::Panicked(m) if m == "probe 7"));
    }

    /// Many callers at once on two slots: two threads start, the others are
    /// refused once both holders pass their limit, and each slot frees when
    /// its thread ends.
    #[test]
    fn parallel_runs_never_start_more_threads_than_slots() {
        let slots = Arc::new(Slots::new(2));
        let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let gate = Arc::new(Mutex::new(gate));
        let callers: Vec<_> = (0..8)
            .map(|_| {
                let (slots, started, gate) = (slots.clone(), started.clone(), gate.clone());
                std::thread::spawn(move || {
                    let work = move || {
                        started.fetch_add(1, Ordering::SeqCst);
                        let _released = gate.lock().map(|gate| gate.recv());
                    };
                    let run = run_bounded("probe", Duration::from_millis(200), Some(slots), work);
                    matches!(run, Bounded::Busy)
                })
            })
            .collect();
        let busy = (callers.into_iter())
            .map(|caller| caller.join().expect("caller"))
            .filter(|busy| *busy)
            .count();
        assert_eq!(started.load(Ordering::SeqCst), 2, "two threads started");
        assert_eq!(busy, 6, "the others were refused");
        assert_eq!(slots.count().running, 2);
        drop(release);
        settle(&slots);
        let count = slots.count();
        assert_eq!((count.running, count.overdue, count.ended), (0, 0, 2));
    }
}
