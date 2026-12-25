//! The helper threads the shell lends to checks (#4138) and to the board
//! view's fill and ratsnest job (#4139): one budget for all that run at the
//! same time. They are shell-own (ADR-0006, "One IO path"); what they run is
//! pure and names no thread.
//!
//! A check never waits for a helper. It runs its jobs on its own thread and
//! borrows the helpers that are free, so two checks share them and neither
//! can block the other. The own thread of each check and of the board job
//! comes on top of the budget.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use pcb_geom::Workers;

/// Sets how many workers one check may use, itself included; `1` is the
/// single-worker reference path.
const WORKERS_ENV: &str = "SIGNEX_DRC_WORKERS";

/// By default one check may use the machine's cores but one.
static CHECKS: LazyLock<Cores> = LazyLock::new(|| {
    let asked = std::env::var(WORKERS_ENV).ok().and_then(|n| n.parse().ok());
    let spare = || std::thread::available_parallelism().map_or(1, |n| n.get() - 1);
    Cores::new(asked.unwrap_or_else(spare))
});

/// The workers every check and board job of this process shares.
pub(crate) fn checks() -> &'static Cores {
    &CHECKS
}

/// Set to `0`, every check of an edit runs in full (#4139): the reference
/// path the reused checks are compared with.
const REUSE_ENV: &str = "SIGNEX_DRC_REUSE";

static REUSE: LazyLock<bool> =
    LazyLock::new(|| std::env::var(REUSE_ENV).map_or(true, |asked| asked != "0"));

/// Whether an edit's check may use an earlier one of the same board.
pub(crate) fn reuse_checks() -> bool {
    *REUSE
}

/// A number of helper threads, lent out and given back.
#[derive(Debug)]
pub(crate) struct Cores {
    free: AtomicUsize,
}

/// Helpers on loan; dropped, also by a panic, they are free again.
struct Loan<'a> {
    free: &'a AtomicUsize,
    helpers: usize,
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        self.free.fetch_add(self.helpers, Ordering::AcqRel);
    }
}

impl Cores {
    /// `workers` in all: the thread that asks and `workers - 1` helpers.
    fn new(workers: usize) -> Self {
        Self {
            free: AtomicUsize::new(workers.saturating_sub(1)),
        }
    }

    /// Up to `wanted` of the free helpers, maybe none.
    fn borrow(&self, wanted: usize) -> Loan<'_> {
        let take = |free: usize| Some(free - free.min(wanted));
        let before = (self.free)
            .try_update(Ordering::AcqRel, Ordering::Acquire, take)
            .unwrap_or(0);
        Loan {
            free: &self.free,
            helpers: before.min(wanted),
        }
    }
}

impl Workers for Cores {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        let loan = self.borrow(count.saturating_sub(1));
        let next = AtomicUsize::new(0);
        let work = || {
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    break;
                }
                job(at);
            }
        };
        // A helper's panic goes on here with its own reason, so a lost job is
        // a failed check that says why (`worker::run_pure`), never a short one.
        std::thread::scope(|scope| {
            let helpers: Vec<_> = (0..loan.helpers).map(|_| scope.spawn(work)).collect();
            work();
            for helper in helpers {
                if let Err(reason) = helper.join() {
                    std::panic::resume_unwind(reason);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::panic::AssertUnwindSafe;
    use std::sync::{Barrier, Mutex};

    use super::*;

    fn ran_on(cores: &Cores, count: usize) -> Vec<usize> {
        let ran = Mutex::new(Vec::new());
        cores.run(count, &|at| ran.lock().expect("no job panics").push(at));
        let mut ran = ran.into_inner().expect("no job panics");
        ran.sort_unstable();
        ran
    }

    #[test]
    fn every_job_runs_once_with_any_number_of_workers() {
        for workers in [1, 2, 4, 8] {
            let cores = Cores::new(workers);
            assert_eq!(ran_on(&cores, 10), (0..10).collect::<Vec<_>>());
            assert_eq!(cores.free.into_inner(), workers - 1, "all given back");
        }
    }

    /// The reason reaches Messages and the agent's answer.
    #[test]
    fn a_helpers_panic_keeps_its_reason_and_gives_the_helper_back() {
        let cores = Cores::new(2);
        let caller = std::thread::current().id();
        // Neither job ends before both have begun, so the helper has one.
        let both = Barrier::new(2);
        let run = AssertUnwindSafe(|| {
            cores.run(2, &|_| {
                both.wait();
                assert!(std::thread::current().id() == caller, "bad ring");
            });
        });
        let reason = std::panic::catch_unwind(run).expect_err("the helper panics");
        assert_eq!(reason.downcast_ref::<&str>(), Some(&"bad ring"));
        assert_eq!(cores.free.into_inner(), 1);
    }

    /// Two edits are checked at the same time: the second finds no helper
    /// free and still finishes, on its own thread.
    #[test]
    fn a_check_with_no_free_helper_still_finishes() {
        let cores = Cores::new(4);
        let all = cores.borrow(3);
        assert_eq!(all.helpers, 3);
        assert_eq!(ran_on(&cores, 5), [0, 1, 2, 3, 4]);
    }
}
