//! The per-library write order (#893).
//!
//! Every library mutation (and every refresh read that follows one) takes a
//! numbered [`Turn`] on its library's [`WriteGate`] while `update` still has
//! the message in hand, so the numbers follow the order the user acted in.
//! The blocking worker then waits for its number before it touches the
//! library. Two quick edits of one library therefore land in the order they
//! were made, whichever worker thread the runtime wakes first, and a read
//! queued behind a write sees that write.
//!
//! A turn is released on drop, so a worker that panics, or a task the
//! runtime drops before it ran, cannot stall the writes behind it (ADR-0003
//! D5): a turn dropped before its number is up is remembered and skipped.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::WritePermit;
use crate::persist::{SaveClaim, hold_claimed};

/// The revision each row got from this app's own latest write to it.
///
/// A queued edit is built from the row the user saw. When an earlier write
/// of this app moved that row on, the edit is rebased onto the row that
/// write produced instead of being refused as stale; a row that changed
/// since for any other reason (another process, another user) is not in
/// step with this ledger and is still refused by the adapter.
#[derive(Debug, Default)]
pub struct OwnRevisions {
    revisions: Mutex<HashMap<signex_library::RowId, Option<u64>>>,
    cascades: Mutex<HashMap<signex_library::RowId, CascadeStep>>,
}

/// One row's move by a primitive-save cascade of this app: the revision it
/// stood at before and the one the cascade gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CascadeStep {
    from: Option<u64>,
    to: Option<u64>,
}

impl OwnRevisions {
    fn map(&self) -> MutexGuard<'_, HashMap<signex_library::RowId, Option<u64>>> {
        self.revisions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn steps(&self) -> MutexGuard<'_, HashMap<signex_library::RowId, CascadeStep>> {
        self.cascades
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The revision this app's last write to `row` produced, if it made one.
    pub fn of(&self, row: signex_library::RowId) -> Option<Option<u64>> {
        self.map().get(&row).copied()
    }

    /// This app just wrote `row`, which now stands at `revision`.
    pub fn record(&self, row: signex_library::RowId, revision: Option<u64>) {
        self.map().insert(row, revision);
        self.steps().remove(&row);
    }

    /// A primitive-save cascade of this app moved `row` from revision
    /// `from` to `to` (#1840).
    pub fn record_cascade(&self, row: signex_library::RowId, from: Option<u64>, to: Option<u64>) {
        // A second cascade that starts where the first one ended continues
        // it: the copy an editor read before both is still only cascaded.
        let from = self
            .steps()
            .get(&row)
            .filter(|step| step.to == from)
            .map_or(from, |step| step.from);
        self.record(row, to);
        self.steps().insert(row, CascadeStep { from, to });
    }

    /// Whether the only write to `row` since a copy at revision `base` was
    /// read is a cascade of this app, and the row still stands where that
    /// cascade left it (`stored`). A row any other writer touched fails
    /// this, so the adapter's stale refusal still guards it.
    pub fn only_cascaded_since(
        &self,
        row: signex_library::RowId,
        base: Option<u64>,
        stored: Option<u64>,
    ) -> bool {
        self.steps()
            .get(&row)
            .is_some_and(|step| step.from == base && step.to == stored)
    }

    /// `row` was deleted.
    pub fn forget(&self, row: signex_library::RowId) {
        self.map().remove(&row);
        self.steps().remove(&row);
    }
}

#[derive(Debug, Default)]
struct GateState {
    /// The number the next [`Turn`] gets.
    next: u64,
    /// The number whose worker may run now.
    serving: u64,
    /// Numbers released before their turn came.
    skipped: BTreeSet<u64>,
    /// How many of the turns handed out and not yet released are writes.
    /// Counted apart from the ticket range so a turn released out of order
    /// (a dropped read task) is not mistaken for a write.
    writes: u64,
}

/// The write order of one library.
#[derive(Debug, Default)]
pub struct WriteGate {
    own: OwnRevisions,
    state: Mutex<GateState>,
    changed: Condvar,
}

impl WriteGate {
    /// The next place on `gate` for a job that is no library write: the edit
    /// lock of one row is given up and taken again in order.
    pub(crate) fn lock_turn(gate: &Arc<Self>) -> Turn {
        Turn::take(gate, true)
    }

    fn lock(&self) -> MutexGuard<'_, GateState> {
        // The state is plain counters; a panic elsewhere cannot leave it
        // half-updated, so a poisoned lock is recovered.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes (and reads queued behind them) that have not finished.
    pub fn pending(&self) -> u64 {
        let state = self.lock();
        state.next - state.serving
    }

    /// Writes that have not finished; reads queued behind them do not count.
    pub fn pending_writes(&self) -> u64 {
        let state = self.lock();
        state.writes
    }

    /// Wait until every turn handed out so far is released, at most `limit`.
    /// `true` when the gate is idle.
    pub fn wait_idle(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut state = self.lock();
        while state.serving != state.next {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        true
    }
}

/// One place in a library's write order. Call [`Self::wait`] on the worker
/// before touching the library; dropping it hands the library to the next.
#[must_use = "a turn that is dropped gives its place to the next writer"]
pub struct Turn {
    gate: Arc<WriteGate>,
    ticket: u64,
    read: bool,
    /// Counts the write as saving while the turn lives, for a library of an
    /// open project (`persist::SaveClaim`).
    claim: Option<SaveClaim>,
}

impl Turn {
    fn take(gate: &Arc<WriteGate>, read: bool) -> Self {
        let mut state = gate.lock();
        let ticket = state.next;
        state.next += 1;
        state.writes += u64::from(!read);
        drop(state);
        Self {
            gate: Arc::clone(gate),
            ticket,
            read,
            claim: None,
        }
    }

    /// What this app's own writes to the library did to its rows.
    pub fn own_revisions(&self) -> &OwnRevisions {
        &self.gate.own
    }

    /// [`Self::wait`], giving up after `limit`. `true` when it is this turn's
    /// time to run.
    pub fn wait_within(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut state = self.gate.lock();
        while state.serving != self.ticket {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            state = self
                .gate
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        true
    }

    /// Block until every earlier turn is released.
    pub fn wait(&self) {
        let mut state = self.gate.lock();
        while state.serving != self.ticket {
            state = self
                .gate
                .changed
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// Run `write`, one call into the library's adapter, under the library's
    /// order slot in the save ledger (`SaveClaim::hold`). Call it once the
    /// turn is up. `write` must wait for no other turn and hold no other
    /// library: a save that writes several libraries holds one at a time.
    pub fn hold<T>(&self, write: impl FnOnce() -> T) -> T {
        hold_claimed(self.claim.as_ref(), write)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut state = self.gate.lock();
        state.writes -= u64::from(!self.read);
        if state.serving == self.ticket {
            state.serving += 1;
            loop {
                let serving = state.serving;
                if !state.skipped.remove(&serving) {
                    break;
                }
                state.serving += 1;
            }
        } else {
            state.skipped.insert(self.ticket);
        }
        drop(state);
        self.gate.changed.notify_all();
        drop(self.claim.take());
    }
}

type Gates = Arc<Mutex<HashMap<PathBuf, Arc<WriteGate>>>>;

/// The write gate of every library, keyed by its `.snxlib` path.
#[derive(Default)]
pub struct LibraryWrites {
    gates: Gates,
}

/// Waits for every library's writes, including the ones that start after
/// the waiter was made. Holds the gates, not the Model, so a worker can use it.
#[derive(Clone)]
pub struct IdleWaiter {
    gates: Gates,
}

fn lock_gates(gates: &Gates) -> MutexGuard<'_, HashMap<PathBuf, Arc<WriteGate>>> {
    gates
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl IdleWaiter {
    /// Wait until no library has a write or read pending, at most `limit`.
    /// `true` when everything is idle.
    pub fn wait_all_idle(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            let busy: Vec<Arc<WriteGate>> = lock_gates(&self.gates)
                .values()
                .filter(|gate| gate.pending() > 0)
                .cloned()
                .collect();
            if busy.is_empty() {
                return true;
            }
            for gate in busy {
                let left = deadline.saturating_duration_since(Instant::now());
                if !gate.wait_idle(left) {
                    return false;
                }
            }
        }
    }
}

impl LibraryWrites {
    /// The next place in the write order of the library at `root`, for the
    /// write `permit` admitted. The turn holds the permit's claim, so the
    /// library counts as saving until the write is over.
    pub fn library_write_turn(&mut self, root: &Path, permit: WritePermit) -> Turn {
        let mut turn = self.next_turn(root);
        turn.claim = permit.claim;
        turn
    }

    /// A place in the write order with no admission, for tests that hold a
    /// library busy.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn turn(&mut self, root: &Path) -> Turn {
        self.next_turn(root)
    }

    fn next_turn(&mut self, root: &Path) -> Turn {
        let mut gates = lock_gates(&self.gates);
        let gate = gates.entry(root.to_path_buf()).or_default();
        Turn::take(gate, false)
    }

    /// The next place in the order of the library at `root` for a worker
    /// that only reads: it still waits for the writes before it, but it is
    /// not a write in [`Self::pending_writes`].
    pub fn read_turn(&mut self, root: &Path) -> Turn {
        let mut gates = lock_gates(&self.gates);
        let gate = gates.entry(root.to_path_buf()).or_default();
        Turn::take(gate, true)
    }

    /// See [`OwnRevisions::only_cascaded_since`]; `false` for a library
    /// this app has not written.
    pub fn only_cascaded_since(
        &self,
        root: &Path,
        row: signex_library::RowId,
        base: Option<u64>,
        stored: Option<u64>,
    ) -> bool {
        self.gate(root)
            .is_some_and(|gate| gate.own.only_cascaded_since(row, base, stored))
    }

    fn gate(&self, root: &Path) -> Option<Arc<WriteGate>> {
        lock_gates(&self.gates).get(root).cloned()
    }

    /// The library roots with a write queued or running.
    pub fn busy_roots(&self) -> Vec<PathBuf> {
        lock_gates(&self.gates)
            .iter()
            .filter(|(_, gate)| gate.pending() > 0)
            .map(|(root, _)| root.clone())
            .collect()
    }

    /// Writes of the library at `root` that have not finished.
    pub fn pending(&self, root: &Path) -> u64 {
        self.gate(root).map_or(0, |gate| gate.pending())
    }

    /// Writes of the library at `root` that have not finished, not counting
    /// reads queued behind them.
    pub fn pending_writes(&self, root: &Path) -> u64 {
        self.gate(root).map_or(0, |gate| gate.pending_writes())
    }

    /// `row` of the library at `root` was deleted.
    pub fn forget(&self, root: &Path, row: signex_library::RowId) {
        if let Some(gate) = self.gate(root) {
            gate.own.forget(row);
        }
    }

    /// A waiter for every library's writes, for the quit path.
    pub fn idle_waiter(&self) -> IdleWaiter {
        IdleWaiter {
            gates: Arc::clone(&self.gates),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_run_in_the_order_they_were_taken() {
        let mut writes = LibraryWrites::default();
        let root = Path::new("a.snxlib");
        let first = writes.turn(root);
        let second = writes.turn(root);
        let order = Arc::new(Mutex::new(Vec::new()));
        // The later turn's worker starts first; it still runs second.
        let late = {
            let order = Arc::clone(&order);
            std::thread::spawn(move || {
                second.wait();
                order.lock().unwrap().push(2);
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        order.lock().unwrap().push(1);
        drop(first);
        late.join().unwrap();
        assert_eq!(*order.lock().unwrap(), vec![1, 2]);
        assert_eq!(writes.pending(root), 0);
    }

    #[test]
    fn a_turn_dropped_unused_does_not_stall_the_ones_behind_it() {
        let mut writes = LibraryWrites::default();
        let root = Path::new("a.snxlib");
        let first = writes.turn(root);
        let second = writes.turn(root);
        let third = writes.turn(root);
        // The second task is dropped before it ran, and before the first
        // finished.
        drop(second);
        drop(first);
        third.wait();
        assert_eq!(writes.pending(root), 1);
        drop(third);
        assert!(
            writes
                .idle_waiter()
                .wait_all_idle(Duration::from_millis(10))
        );
    }

    #[test]
    fn the_waiter_sees_writes_that_start_after_it_was_made() {
        let mut writes = LibraryWrites::default();
        let waiter = writes.idle_waiter();
        // A library that had no gate when the waiter was made.
        let late = writes.turn(Path::new("late.snxlib"));
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(late);
        });
        let started = Instant::now();
        assert!(waiter.wait_all_idle(Duration::from_secs(5)));
        assert!(started.elapsed() >= Duration::from_millis(150));
        releaser.join().unwrap();
    }

    #[test]
    fn a_read_released_out_of_order_is_not_counted_as_a_write() {
        let mut writes = LibraryWrites::default();
        let root = Path::new("a.snxlib");
        let write = writes.turn(root);
        let read = writes.read_turn(root);
        // The read's task is dropped while the write ahead of it still runs.
        drop(read);
        assert_eq!(writes.pending_writes(root), 1);
        drop(write);
        assert_eq!(writes.pending_writes(root), 0);
    }

    #[test]
    fn a_turn_stops_waiting_at_its_limit_and_runs_once_it_is_up() {
        let mut writes = LibraryWrites::default();
        let root = Path::new("a.snxlib");
        let read = writes.read_turn(root);
        let write = writes.turn(root);
        assert!(!write.wait_within(Duration::from_millis(20)));
        drop(read);
        assert!(write.wait_within(Duration::from_millis(20)));
    }

    #[test]
    fn wait_idle_gives_up_at_its_limit() {
        let mut writes = LibraryWrites::default();
        let root = Path::new("a.snxlib");
        let held = writes.turn(root);
        assert!(
            !writes
                .idle_waiter()
                .wait_all_idle(Duration::from_millis(30))
        );
        drop(held);
        assert!(
            writes
                .idle_waiter()
                .wait_all_idle(Duration::from_millis(30))
        );
    }
}
