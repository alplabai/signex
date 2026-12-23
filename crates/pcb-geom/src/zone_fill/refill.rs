//! The fills of a board computed from the fills of an earlier version of it
//! (#3957): the pours `zones_affected_by` names fill again, in fill order,
//! and every other pour keeps its fill. The result is the same as
//! [`zone_fills`] of the new board.

use std::collections::BTreeSet;

use signex_types::pcb::PcbBoard;

use super::affected::zones_affected_by;
use super::{FillPlan, MissingFills, ZoneFills, pour_fill_order, zone_fills};
use crate::workers::{OneWorker, Workers};

/// The fills of every pour of `after`, as [`zone_fills`] gives them, from
/// `before_fills`, which must be [`zone_fills`] of `before`: only the pours
/// the change from `before` can reach fill again. A change every pour reads
/// (an outline, a pour, a rule, a part's cutout: `changes`) fills them all.
pub fn zone_fills_after(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
) -> ZoneFills {
    zones_affected_by(before, after)
        .and_then(|affected| refill(after, before_fills, &affected))
        .unwrap_or_else(|| zone_fills(after))
}

/// [`zone_fills_after`] with the layers filled on `workers`; `None` when
/// every pour must fill again, which is left to the caller (#4139).
///
/// # Errors
///
/// [`MissingFills`] when `workers` did not run every part.
pub fn zone_fills_after_on(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    workers: &dyn Workers,
) -> Option<Result<ZoneFills, MissingFills>> {
    let affected = zones_affected_by(before, after)?;
    refill_on(after, before_fills, &affected, workers)
}

/// The fills of `after` with the pours in `affected` filled again and every
/// other pour taken from `before_fills`; `None` when `before_fills` holds
/// no result for one of those (they are not the fills of this board's
/// pours).
pub(super) fn refill(
    after: &PcbBoard,
    before_fills: &ZoneFills,
    affected: &BTreeSet<usize>,
) -> Option<ZoneFills> {
    refill_on(after, before_fills, affected, &OneWorker)?.ok()
}

/// [`refill`] with the layers filled on `workers`.
fn refill_on(
    after: &PcbBoard,
    before_fills: &ZoneFills,
    affected: &BTreeSet<usize>,
    workers: &dyn Workers,
) -> Option<Result<ZoneFills, MissingFills>> {
    let order = pour_fill_order(after);
    let kept = |index: usize| {
        if affected.contains(&index) {
            return None;
        }
        let uuid = after.zones[index].uuid;
        if let Some(fill) = before_fills.of(index) {
            return (fill.zone == uuid).then_some(Ok(fill));
        }
        (before_fills.unfilled.iter())
            .find(|(at, id, _)| *at == index && *id == uuid)
            .map(|(_, _, why)| Err(*why))
    };
    let complete = order
        .iter()
        .all(|&index| affected.contains(&index) || kept(index).is_some());
    complete.then(|| {
        let plan = FillPlan::of(after, order, true);
        plan.fill_keeping_on(workers, |index| kept(index).map(|r| r.cloned()))
    })
}

#[cfg(test)]
#[path = "refill_tests.rs"]
mod tests;
