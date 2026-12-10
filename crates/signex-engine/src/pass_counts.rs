//! Test-only tallies of whole-collection passes, so a test can pin that a
//! cost follows the edit, not the edit times the sheet (#3754). Per thread,
//! so tests running side by side do not see each other's passes.

use std::cell::Cell;

/// A pass a test counts.
#[derive(Clone, Copy)]
pub(crate) enum Pass {
    /// A walk of the sheet's wires to find one by id while pruning locks.
    LockWireLookup,
    /// The name of a locked object formatted for a refusal or skip notice.
    LockName,
    /// A `retain` over a sheet collection while deleting.
    DeleteRetain,
    /// A walk of a sheet collection to find one copied item.
    ClipboardLookup,
    /// A build of the points where something other than a wire attaches.
    OccupiedPoints,
}

const PASSES: usize = 5;

thread_local! {
    static COUNTS: Cell<[usize; PASSES]> = const { Cell::new([0; PASSES]) };
}

/// One more `pass`.
pub(crate) fn note(pass: Pass) {
    COUNTS.with(|counts| {
        let mut now = counts.get();
        now[pass as usize] += 1;
        counts.set(now);
    });
}

/// How many `pass`es ran since the last call for it, and restart its count.
pub(crate) fn take(pass: Pass) -> usize {
    COUNTS.with(|counts| {
        let mut now = counts.get();
        let taken = std::mem::take(&mut now[pass as usize]);
        counts.set(now);
        taken
    })
}
