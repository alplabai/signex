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

static CHECKS: LazyLock<Cores> = LazyLock::new(|| Cores::new(workers(asked(), None, machine())));

/// The workers every check and board job of this process shares.
pub(crate) fn checks() -> &'static Cores {
    &CHECKS
}

/// Use what Preferences chose (`None` is Automatic) from the next job on.
pub(crate) fn use_check_cores(chosen: Option<usize>) {
    CHECKS.set_workers(workers(asked(), chosen, machine()));
}

/// The cores of this machine, asked of the system once.
pub(crate) fn machine() -> usize {
    static MACHINE: LazyLock<usize> =
        LazyLock::new(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    *MACHINE
}

fn asked() -> Option<usize> {
    std::env::var(WORKERS_ENV).ok().and_then(|n| n.parse().ok())
}

/// What [`WORKERS_ENV`] asks for, else what the person chose, as far as the
/// machine has it, else Automatic: all cores but one.
fn workers(asked: Option<usize>, chosen: Option<usize>, machine: usize) -> usize {
    asked
        .or(chosen.map(|cores| cores.min(machine)))
        .unwrap_or(machine.saturating_sub(1))
        .max(1)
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
    helpers: AtomicUsize,
    /// Counted apart from `helpers`, so that can change while some are out.
    lent: AtomicUsize,
}

/// Helpers on loan; dropped, also by a panic, they are free again.
struct Loan<'a> {
    lent: &'a AtomicUsize,
    helpers: usize,
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        self.lent.fetch_sub(self.helpers, Ordering::AcqRel);
    }
}

impl Cores {
    /// `workers` in all: the thread that asks and `workers - 1` helpers.
    fn new(workers: usize) -> Self {
        Self {
            helpers: AtomicUsize::new(workers.saturating_sub(1)),
            lent: AtomicUsize::new(0),
        }
    }

    /// Lend as [`Self::new`] would from now on; helpers already out finish.
    fn set_workers(&self, workers: usize) {
        (self.helpers).store(workers.saturating_sub(1), Ordering::Release);
    }

    #[cfg(test)]
    pub(crate) fn helpers(&self) -> usize {
        self.helpers.load(Ordering::Acquire)
    }

    /// Up to `wanted` of the free helpers, maybe none.
    fn borrow(&self, wanted: usize) -> Loan<'_> {
        let all = self.helpers.load(Ordering::Acquire);
        let free = |lent: usize| all.saturating_sub(lent).min(wanted);
        let before = (self.lent)
            .try_update(Ordering::AcqRel, Ordering::Acquire, |lent| {
                Some(lent + free(lent))
            })
            .unwrap_or(all);
        Loan {
            lent: &self.lent,
            helpers: free(before),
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
            assert_eq!(cores.lent.into_inner(), 0, "all given back");
        }
    }

    #[test]
    fn automatic_leaves_one_core_and_the_variable_beats_the_choice() {
        let automatic = [1, 2, 12].map(|machine| workers(None, None, machine));
        assert_eq!(automatic, [1, 1, 11]);
        assert_eq!(workers(None, Some(6), 12), 6);
        assert_eq!(workers(None, Some(12), 8), 8, "no more than there are");
        assert_eq!(workers(Some(2), Some(6), 12), 2);
        assert_eq!(workers(Some(0), None, 12), 1);
    }

    #[test]
    fn a_new_number_holds_from_the_next_job_and_loans_come_back() {
        let cores = Cores::new(8);
        let out = cores.borrow(7);
        cores.set_workers(4);
        assert_eq!(cores.borrow(7).helpers, 0, "seven of three are out");
        drop(out);
        assert_eq!(cores.borrow(7).helpers, 3);
        cores.set_workers(8);
        assert_eq!(cores.borrow(7).helpers, 7);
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
        assert_eq!(cores.lent.into_inner(), 0);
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
