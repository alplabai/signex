//! Test-only tallies of bake passes, so a test can pin that a cost follows
//! the sketch, not the sketch times the instances or the bake modules
//! (#3763). Per thread, so tests running side by side do not see each
//! other's passes.

use std::cell::Cell;

/// A pass a test counts.
#[derive(Clone, Copy)]
pub(crate) enum Pass {
    /// A walk of one closed profile's edges (`trace_closed_profile_entities`).
    ProfileTrace,
    /// A bake of one pattern's instances (`array::bake_pattern`).
    PatternBake,
    /// A resolution of the sketch's parameter table into unit families
    /// (`params::table_units`).
    ParameterFamilies,
}

const PASSES: usize = 3;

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
#[cfg(test)]
pub(crate) fn take(pass: Pass) -> usize {
    COUNTS.with(|counts| {
        let mut now = counts.get();
        let taken = std::mem::take(&mut now[pass as usize]);
        counts.set(now);
        taken
    })
}
